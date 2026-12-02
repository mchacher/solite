//! ZCL frames (Read and Report Attributes, Configure Reporting, Default Response, IAS zone):
//! bytes in, types out; and the Default Response the coordinator sends, against the scripted
//! radio.

use solite_core::radio::NetworkSettings;
use solite_core::radio::measures::{self, Value};
use solite_core::radio::zcl::*;
use solite_sim::{
    Harness, Ncp, SentMessage, harness, report_frame, report_frame_with_control, temperature_report,
};

/// A Read Attributes response frame with the given records (already encoded).
fn response(tsn: u8, records: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x18, tsn, 0x01];
    frame.extend_from_slice(records);
    frame
}

fn string_record(id: u16, text: &[u8]) -> Vec<u8> {
    let mut bytes = id.to_le_bytes().to_vec();
    bytes.extend_from_slice(&[0x00, 0x42, text.len() as u8]);
    bytes.extend_from_slice(text);
    bytes
}

#[test]
fn read_attributes_request_for_manufacturer_and_model_is_10_tsn_00_04_00_05_00() {
    assert_eq!(
        read_attributes_request(
            0x2A,
            &[ATTRIBUTE_MANUFACTURER_NAME, ATTRIBUTE_MODEL_IDENTIFIER]
        ),
        vec![0x10, 0x2A, 0x00, 0x04, 0x00, 0x05, 0x00]
    );
}

#[test]
fn response_with_two_strings_gives_manufacturer_and_model() {
    let mut records = string_record(0x0004, b"eWeLink");
    records.extend(string_record(0x0005, b"TH01"));
    let parsed = parse_read_attributes_response(&response(0x2A, &records)).unwrap();
    assert_eq!(parsed.tsn, 0x2A);
    assert_eq!(parsed.string(ATTRIBUTE_MANUFACTURER_NAME), Some("eWeLink"));
    assert_eq!(parsed.string(ATTRIBUTE_MODEL_IDENTIFIER), Some("TH01"));
}

#[test]
fn response_with_manufacturer_unsupported_gives_manufacturer_unknown_and_model_read() {
    let mut records = vec![0x04, 0x00, 0x86]; // status 0x86: unsupported attribute
    records.extend(string_record(0x0005, b"TH01"));
    let parsed = parse_read_attributes_response(&response(1, &records)).unwrap();
    assert_eq!(parsed.string(ATTRIBUTE_MANUFACTURER_NAME), None);
    assert_eq!(parsed.string(ATTRIBUTE_MODEL_IDENTIFIER), Some("TH01"));
}

#[test]
fn a_string_longer_than_the_frame_is_unknown_and_does_not_panic() {
    // Length 20, 3 bytes of text.
    let records = [0x04, 0x00, 0x00, 0x42, 20, b'a', b'b', b'c'];
    let parsed = parse_read_attributes_response(&response(1, &records)).unwrap();
    assert_eq!(parsed.string(ATTRIBUTE_MANUFACTURER_NAME), None);
    // Cut in the middle of a record header, or right after the type: no panic either.
    for cut in 3..records.len() {
        let _ = parse_read_attributes_response(&response(1, &records[..cut]));
    }
}

#[test]
fn a_default_response_is_not_a_read_response() {
    assert_eq!(
        parse_read_attributes_response(&[0x18, 0x2A, 0x0B, 0x00, 0x00]),
        Err(ZclError::NotReadResponse)
    );
    assert_eq!(
        parse_read_attributes_response(&[0x18]),
        Err(ZclError::TooShort)
    );
}

/// A temperature record: attribute 0, int16.
fn temperature_record(hundredths: i16) -> (u16, u8, Vec<u8>) {
    (0x0000, 0x29, hundredths.to_le_bytes().to_vec())
}

/// The temperatures (in hundredths) the measures of a frame on cluster 0x0402 give.
fn temperatures(frame: &[u8]) -> Vec<f64> {
    let report = parse_attribute_report(frame).unwrap();
    measures::from_records(0x0402, &report.records)
        .into_iter()
        .map(|m| match m.value {
            Value::Number(n) => n,
            Value::Bool(_) | Value::Action(_) => panic!("{m:?}"),
        })
        .collect()
}

#[test]
fn report_attributes_with_two_temperature_records_gives_two_values() {
    let frame = report_frame(7, &[temperature_record(1952), temperature_record(1960)]);
    let report = parse_attribute_report(&frame).unwrap();
    assert_eq!(report.tsn, 7);
    assert_eq!(report.records.len(), 2);
    assert_eq!(report.records[0].data_type, 0x29);
    assert_eq!(report.records[0].value, 1952i16.to_le_bytes().to_vec());
    assert_eq!(temperatures(&frame), vec![19.52, 19.6]);
}

#[test]
fn a_report_cut_in_the_middle_of_a_record_gives_the_complete_records_and_does_not_panic() {
    let frame = report_frame(7, &[temperature_record(1952), temperature_record(1960)]);
    for cut in 0..frame.len() {
        let _ = parse_attribute_report(&frame[..cut]);
    }
    let cut = &frame[..frame.len() - 1];
    assert_eq!(temperatures(cut), vec![19.52]);
}

#[test]
fn a_report_whose_first_record_is_a_string_then_a_temperature_gives_the_temperature() {
    let mut records = vec![(0x0004, 0x42, vec![3, b'a', b'b', b'c'])];
    records.push(temperature_record(2100));
    let frame = report_frame(1, &records);
    let report = parse_attribute_report(&frame).unwrap();
    assert_eq!(report.records.len(), 2);
    assert_eq!(temperatures(&frame), vec![21.0]);
    // A string with a 2-byte length (0x44) is skipped the same way.
    let records = [
        (0x0004, 0x44, vec![2, 0, b'a', b'b']),
        temperature_record(2100),
    ];
    assert_eq!(temperatures(&report_frame(1, &records)), vec![21.0]);
}

#[test]
fn a_report_with_a_record_of_unknown_length_then_a_temperature_gives_nothing_after_it() {
    // 0x48 is an array: its size is not known.
    let records = [
        temperature_record(1000),
        (0x0010, 0x48, vec![0x20, 0x01, 0x00, 0x05]),
        temperature_record(2100),
    ];
    let frame = report_frame(1, &records);
    assert_eq!(temperatures(&frame), vec![10.0]);
}

#[test]
fn a_read_attributes_response_record_with_status_86_then_a_temperature_record_gives_the_temperature()
 {
    let mut frame = vec![0x18, 5, 0x01];
    frame.extend_from_slice(&[0x01, 0x00, 0x86]); // attribute 1, unsupported
    frame.extend_from_slice(&[0x00, 0x00, 0x00, 0x29]); // attribute 0, success, int16
    frame.extend_from_slice(&2100i16.to_le_bytes());
    assert_eq!(temperatures(&frame), vec![21.0]);
}

#[test]
fn configure_reporting_request_for_occupancy_has_no_change_field() {
    let frame = configure_reporting_request(
        3,
        &[ReportingRecord {
            attribute: 0x0000,
            data_type: 0x18,
            min_interval: 0,
            max_interval: 3600,
            change: None,
        }],
    );
    assert_eq!(
        frame,
        vec![
            0x10, 3, 0x06, 0x00, 0x00, 0x00, 0x18, 0x00, 0x00, 0x10, 0x0E
        ]
    );
}

#[test]
fn configure_reporting_request_for_battery_percentage_has_a_uint8_change_of_2() {
    let frame = configure_reporting_request(
        4,
        &[ReportingRecord {
            attribute: 0x0021,
            data_type: 0x20,
            min_interval: 3600,
            max_interval: 62_000,
            change: Some(2),
        }],
    );
    assert_eq!(
        frame,
        vec![
            0x10, 4, 0x06, 0x00, 0x21, 0x00, 0x20, 0x10, 0x0E, 0x30, 0xF2, 0x02
        ]
    );
}

#[test]
fn configure_reporting_request_for_a_uint48_summation_has_a_six_byte_change() {
    let frame = configure_reporting_request(
        5,
        &[ReportingRecord {
            attribute: 0x0000,
            data_type: 0x25,
            min_interval: 60,
            max_interval: 600,
            change: Some(1),
        }],
    );
    assert_eq!(
        frame,
        vec![
            0x10, 5, 0x06, 0x00, 0x00, 0x00, 0x25, 0x3C, 0x00, 0x58, 0x02, 1, 0, 0, 0, 0, 0
        ]
    );
}

#[test]
fn configure_reporting_response_with_the_single_byte_00_accepts_everything() {
    let response = parse_configure_reporting_response(&[0x18, 9, 0x07, 0x00]).unwrap();
    assert_eq!(response.tsn, 9);
    assert!(response.refused.is_empty());
}

#[test]
fn default_response_86_to_configure_reporting_is_a_failure_of_the_cluster() {
    let response = parse_default_response(&[0x18, 9, 0x0B, 0x06, 0x86]).unwrap();
    assert_eq!(
        response,
        DefaultResponse {
            tsn: 9,
            command: 0x06,
            status: 0x86
        }
    );
    // It is not a Configure Reporting Response.
    assert_eq!(
        parse_configure_reporting_response(&[0x18, 9, 0x0B, 0x06, 0x86]),
        Err(ZclError::WrongCommand)
    );
}

#[test]
fn configure_reporting_request_for_temperature_is_direction_0_attribute_type_29_30_3600_change_20_little_endian()
 {
    let frame = configure_reporting_request(
        0x21,
        &[ReportingRecord {
            attribute: 0x0000,
            data_type: 0x29,
            min_interval: 30,
            max_interval: 3600,
            change: Some(20),
        }],
    );
    assert_eq!(
        frame,
        vec![
            0x10, 0x21, 0x06, // control, tsn, command
            0x00, // direction
            0x00, 0x00, // attribute
            0x29, // type
            0x1E, 0x00, // min 30
            0x10, 0x0E, // max 3600
            0x14, 0x00, // change 20
        ]
    );
}

#[test]
fn configure_reporting_response_all_success_is_accepted_and_one_failure_names_its_attribute() {
    let all = parse_configure_reporting_response(&[
        0x18, 1, 0x07, 0x00, 0x00, 0x21, 0x00, 0x00, 0x00, 0x20, 0x00,
    ])
    .unwrap();
    assert!(all.refused.is_empty());
    let one = parse_configure_reporting_response(&[
        0x18, 1, 0x07, 0x00, 0x00, 0x21, 0x00, 0x8C, 0x00, 0x20, 0x00,
    ])
    .unwrap();
    assert_eq!(one.refused, vec![(0x0020, 0x8C)]);
}

#[test]
fn ias_zone_status_change_0001_is_an_alarm_and_0004_a_tamper() {
    // Cluster-specific, from the server, command 0: zone status, extended status, zone id, delay.
    let frame = |status: u16| {
        let mut f = vec![0x09, 1, 0x00];
        f.extend_from_slice(&status.to_le_bytes());
        f.extend_from_slice(&[0, 0, 0, 0]);
        f
    };
    let kinds = |status: u16| {
        let zone = parse_zone_status_change(&frame(status)).unwrap();
        measures::from_zone_status(zone)
            .into_iter()
            .map(|m| (m.kind, m.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(0x0001),
        vec![
            ("alarm", Value::Bool(true)),
            ("tamper", Value::Bool(false)),
            ("battery_low", Value::Bool(false))
        ]
    );
    assert_eq!(
        kinds(0x0004),
        vec![
            ("alarm", Value::Bool(false)),
            ("tamper", Value::Bool(true)),
            ("battery_low", Value::Bool(false))
        ]
    );
    assert_eq!(
        parse_zone_status_change(&report_frame(1, &[])),
        Err(ZclError::WrongCommand)
    );
}

#[test]
fn the_default_response_to_a_report_echoes_the_tsn_and_is_none_when_the_device_disabled_it() {
    // A report that asks for one: from the server (0x08), default response not disabled.
    let report = report_frame_with_control(0x08, 0x42, &[temperature_record(1952)]);
    assert_eq!(
        default_response(0x0402, &report),
        Some(vec![0x10, 0x42, 0x0B, 0x0A, 0x00])
    );
    // The device disabled it (0x18): none.
    assert_eq!(
        default_response(0x0402, &temperature_report(0x42, 1952)),
        None
    );
    // A manufacturer-specific frame: the code is echoed.
    let mut with_code = vec![0x0C, 0x34, 0x12, 0x43, 0x0A];
    with_code.extend_from_slice(&[0x00, 0x00, 0x29, 0xA0, 0x07]);
    assert_eq!(
        default_response(0x0402, &with_code),
        Some(vec![0x14, 0x34, 0x12, 0x43, 0x0B, 0x0A, 0x00])
    );
    // A Default Response never gets one.
    assert_eq!(default_response(0x0402, &[0x08, 1, 0x0B, 0x06, 0x00]), None);
}

#[test]
fn a_single_failure_status_byte_is_a_failure_of_the_whole_command() {
    let response = parse_configure_reporting_response(&[0x18, 9, 0x07, 0x86]).unwrap();
    assert_eq!(response.failed, Some(0x86));
    assert!(response.refused.is_empty());
    let accepted = parse_configure_reporting_response(&[0x18, 9, 0x07, 0x00]).unwrap();
    assert_eq!(accepted.failed, None);
}

#[test]
fn manufacturer_specific_frames_give_no_attributes_and_no_zone_status() {
    // The standard report of a temperature, with the manufacturer-specific bit and a code.
    let mut report = vec![0x1C, 0x34, 0x12, 0x01, 0x0A];
    report.extend_from_slice(&[0x00, 0x00, 0x29, 0xA0, 0x07]);
    assert_eq!(
        parse_attribute_report(&report),
        Err(ZclError::ManufacturerSpecific)
    );
    let zone = [0x0D, 0x34, 0x12, 0x01, 0x00, 0x01, 0x00, 0, 0, 0, 0];
    assert_eq!(
        parse_zone_status_change(&zone),
        Err(ZclError::ManufacturerSpecific)
    );
}

#[test]
fn the_default_response_status_follows_the_kind_of_command() {
    // Read Attributes request from a device (client to server, default response not disabled).
    assert_eq!(
        default_response(0x0000, &[0x00, 0x21, 0x00, 0x00, 0x00]),
        Some(vec![0x18, 0x21, 0x0B, 0x00, 0x82])
    );
    // A cluster-specific command sent to us that the coordinator does not decode (on/off 0x41).
    assert_eq!(
        default_response(0x0006, &[0x01, 0x22, 0x41]),
        Some(vec![0x18, 0x22, 0x0B, 0x41, 0x81])
    );
    // A remote's toggle, decoded into `action` (spec 049): success.
    assert_eq!(
        default_response(0x0006, &[0x01, 0x22, 0x02]),
        Some(vec![0x18, 0x22, 0x0B, 0x02, 0x00])
    );
    // A cluster-specific notification from the device: success.
    assert_eq!(
        default_response(0x0500, &[0x09, 0x23, 0x00, 0x01, 0x00, 0, 0, 0, 0]),
        Some(vec![0x10, 0x23, 0x0B, 0x00, 0x00])
    );
    // A response (Read Attributes Response) asking for one: success.
    assert_eq!(
        default_response(0x0000, &[0x08, 0x24, 0x01]),
        Some(vec![0x10, 0x24, 0x0B, 0x01, 0x00])
    );
    // A command that has its own response (IAS Zone Enroll Request): none.
    assert_eq!(
        default_response(0x0500, &[0x09, 0x25, 0x01, 0x15, 0x00, 0x34, 0x12]),
        None
    );
}

// The Default Response the coordinator sends, against the scripted radio.

const SENDER: u16 = 0x2222;

fn started(protocol: u8) -> Harness {
    let mut ncp = Ncp::recording();
    ncp.protocol = protocol;
    let mut h = harness(ncp);
    h.radio.identify().unwrap();
    h.radio
        .start_network(
            &NetworkSettings::default(),
            None,
            false,
            &mut |buffer: &mut [u8]| -> Result<(), String> {
                buffer.fill(0x11);
                if buffer.len() == 2 {
                    buffer.copy_from_slice(&[0x2B, 0x1A]);
                }
                Ok(())
            },
            &mut |_| Ok(()),
        )
        .unwrap();
    h
}

fn poll(h: &mut Harness) {
    let end = h.clock.get() + 500;
    while h.clock.get() < end {
        h.radio.poll_pairing().unwrap();
    }
}

fn sent(h: &Harness) -> Vec<SentMessage> {
    h.ncp.borrow().sent.clone()
}

#[test]
fn a_default_response_received_gets_nothing_back() {
    let mut h = started(13);
    // From the server, default response not disabled, even so.
    h.ncp
        .borrow_mut()
        .inject(SENDER, 0x0104, 0x0402, 1, &[0x08, 0x10, 0x0B, 0x06, 0x00]);
    poll(&mut h);
    assert!(sent(&h).is_empty());
}

#[test]
fn the_same_report_received_twice_with_the_same_tsn_gets_one_default_response() {
    let mut h = started(13);
    let report = report_frame_with_control(0x08, 0x42, &[temperature_record(1952)]);
    for _ in 0..2 {
        h.ncp
            .borrow_mut()
            .inject(SENDER, 0x0104, 0x0402, 3, &report);
        poll(&mut h);
    }
    let sent = sent(&h);
    assert_eq!(sent.len(), 1, "{sent:?}");
    // To the sender, on the cluster, from the endpoint addressed (1) to the endpoint that sent (3).
    assert_eq!(sent[0].destination, SENDER);
    assert_eq!((sent[0].profile, sent[0].cluster), (0x0104, 0x0402));
    assert_eq!(
        (sent[0].source_endpoint, sent[0].destination_endpoint),
        (1, 3)
    );
    assert_eq!(sent[0].message, vec![0x10, 0x42, 0x0B, 0x0A, 0x00]);
    // Another transaction number gets its own.
    let next = report_frame_with_control(0x08, 0x43, &[temperature_record(1952)]);
    h.ncp.borrow_mut().inject(SENDER, 0x0104, 0x0402, 3, &next);
    poll(&mut h);
    assert_eq!(self::sent(&h).len(), 2);
}

#[test]
fn a_report_with_default_response_disabled_or_a_broadcast_gets_no_default_response() {
    let mut h = started(13);
    h.ncp.borrow_mut().inject(
        SENDER,
        0x0104,
        0x0402,
        1,
        &temperature_report(0x42, 1952), // 0x18: disabled
    );
    let asks = report_frame_with_control(0x08, 0x44, &[temperature_record(1952)]);
    h.ncp
        .borrow_mut()
        .inject_kind(0x04, SENDER, 0x0104, 0x0402, 1, &asks); // broadcast
    h.ncp
        .borrow_mut()
        .inject_kind(0x02, SENDER, 0x0104, 0x0402, 1, &asks); // multicast
    poll(&mut h);
    assert!(sent(&h).is_empty());
}

#[test]
fn write_attributes_of_the_cie_address_is_the_attribute_then_type_f0_then_the_eui64_little_endian()
{
    use solite_core::radio::zcl::write_cie_address_request;
    let eui = [0x8C, 0x6F, 0xB9, 0xFF, 0xFE, 0x12, 0x34, 0x56];
    assert_eq!(
        write_cie_address_request(0x21, &eui),
        vec![
            0x10, 0x21, 0x02, 0x10, 0x00, 0xF0, 0x56, 0x34, 0x12, 0xFE, 0xFF, 0xB9, 0x6F, 0x8C
        ]
    );
}

#[test]
fn the_zone_enroll_response_is_success_and_zone_23_with_the_default_response_disabled() {
    use solite_core::radio::zcl::zone_enroll_response;
    assert_eq!(
        zone_enroll_response(0x42),
        vec![0x11, 0x42, 0x00, 0x00, 0x17]
    );
}

#[test]
fn a_zone_enroll_request_gives_its_zone_type_and_manufacturer_code() {
    use solite_core::radio::zcl::{ZoneEnrollRequest, parse_zone_enroll_request};
    // Cluster-specific, from the server, command 1: zone type 0x000D, manufacturer code 0x1234.
    let frame = [0x09, 0x33, 0x01, 0x0D, 0x00, 0x34, 0x12];
    assert_eq!(
        parse_zone_enroll_request(&frame),
        Ok(ZoneEnrollRequest {
            tsn: 0x33,
            zone_type: 0x000D,
            manufacturer_code: 0x1234
        })
    );
    // A status change is not a request, and a request cut short is an error.
    assert_eq!(
        parse_zone_enroll_request(&[0x09, 0x33, 0x00, 0x01, 0x00]),
        Err(ZclError::WrongCommand)
    );
    assert_eq!(
        parse_zone_enroll_request(&[0x09, 0x33, 0x01, 0x0D, 0x00]),
        Err(ZclError::TooShort)
    );
}

// ---- Spec 011: commands to a device ----

#[test]
fn on_off_and_toggle_are_01_tsn_01_01_tsn_00_and_01_tsn_02_on_the_on_off_cluster() {
    // Frame control 0x01: cluster-specific, client to server, a Default Response asked for.
    assert_eq!(Command::On.frame(0x2A), vec![0x01, 0x2A, 0x01]);
    assert_eq!(Command::Off.frame(0x2A), vec![0x01, 0x2A, 0x00]);
    assert_eq!(Command::Toggle.frame(0x2A), vec![0x01, 0x2A, 0x02]);
    for command in [Command::On, Command::Off, Command::Toggle] {
        assert_eq!(command.cluster(), CLUSTER_ON_OFF);
        // The id a Default Response carries back is the third byte of the frame.
        assert_eq!(command.frame(1)[2], command.id());
    }
}

#[test]
fn move_to_level_with_on_off_200_is_01_tsn_04_c8_then_the_transition_and_the_options() {
    assert_eq!(
        Command::MoveToLevel(200).frame(0x05),
        vec![0x01, 0x05, 0x04, 0xC8, 0x00, 0x00, 0x00, 0x00]
    );
    assert_eq!(Command::MoveToLevel(0).cluster(), CLUSTER_LEVEL_CONTROL);
    assert_eq!(Command::MoveToLevel(0).id(), 0x04);
}

#[test]
fn move_to_color_temperature_370_is_01_tsn_0a_then_the_mireds_and_zeros() {
    let command = Command::MoveToColorTemperature(370);
    assert_eq!(
        command.frame(0x06),
        vec![0x01, 0x06, 0x0A, 0x72, 0x01, 0x00, 0x00, 0x00, 0x00]
    );
    assert_eq!(command.cluster(), 0x0300);
    assert_eq!(command.id(), 0x0A);
}

#[test]
fn move_to_color_is_01_tsn_07_then_x_y_and_zeros() {
    let command = Command::MoveToColor {
        x: 0x5000,
        y: 0x5500,
    };
    assert_eq!(
        command.frame(0x07),
        vec![
            0x01, 0x07, 0x07, 0x00, 0x50, 0x00, 0x55, 0x00, 0x00, 0x00, 0x00
        ]
    );
    assert_eq!(command.cluster(), 0x0300);
    assert_eq!(command.id(), 0x07);
}

#[test]
fn move_to_hue_and_saturation_is_01_tsn_06_then_hue_saturation_and_zeros() {
    let command = Command::MoveToHueSaturation {
        hue: 84,
        saturation: 254,
    };
    assert_eq!(
        command.frame(0x08),
        vec![0x01, 0x08, 0x06, 0x54, 0xFE, 0x00, 0x00, 0x00, 0x00]
    );
    assert_eq!(command.cluster(), 0x0300);
    assert_eq!(command.id(), 0x06);
}

// ---- A remote's commands (spec 049) ----

/// A command a remote sends: cluster-specific, client to server.
fn remote_frame(command: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x01, 0x07, command];
    frame.extend_from_slice(payload);
    frame
}

#[test]
fn every_command_of_the_table_gives_its_action_name() {
    let table: [(u16, u8, &[u8], &str); 14] = [
        (0x0006, 0x00, &[], "off"),
        (0x0006, 0x01, &[], "on"),
        (0x0006, 0x02, &[], "toggle"),
        (0x0006, 0x40, &[0x00, 0x00], "off"),
        (0x0006, 0x42, &[0x00, 0x32, 0x00, 0x00, 0x00], "on"),
        (0x0008, 0x01, &[0x00, 0x32], "brightness_move_up"),
        (0x0008, 0x05, &[0x01, 0x32], "brightness_move_down"),
        (
            0x0008,
            0x02,
            &[0x00, 0x20, 0x05, 0x00],
            "brightness_step_up",
        ),
        (
            0x0008,
            0x06,
            &[0x01, 0x20, 0x05, 0x00],
            "brightness_step_down",
        ),
        (0x0008, 0x03, &[], "brightness_stop"),
        (0x0008, 0x07, &[], "brightness_stop"),
        (0x0005, 0x05, &[0x00, 0x00, 0x03], "recall_3"),
        (0x0005, 0x05, &[0x01, 0x00, 0xFF], "recall_255"),
        (0x0005, 0x05, &[0x00, 0x00, 0x00], "recall_0"),
    ];
    for (cluster, command, payload, name) in table {
        let action = parse_remote_command(cluster, &remote_frame(command, payload));
        assert_eq!(
            action.map(Action::name),
            Ok(name.to_string()),
            "{cluster:#06X} {command:#04X}"
        );
    }
}

#[test]
fn recall_scene_7_is_recall_7() {
    assert_eq!(
        parse_remote_command(0x0005, &remote_frame(0x05, &[0x00, 0x00, 0x07])),
        Ok(Action::Recall(7))
    );
    assert_eq!(Action::Recall(7).name(), "recall_7");
}

#[test]
fn an_unknown_command_a_global_frame_or_a_server_frame_gives_no_action() {
    // Move to Level (0x00 of Level) is not in the table.
    assert_eq!(
        parse_remote_command(0x0008, &remote_frame(0x00, &[0x80, 0x00, 0x00])),
        Err(ZclError::WrongCommand)
    );
    // Another cluster.
    assert_eq!(
        parse_remote_command(0x0300, &remote_frame(0x02, &[])),
        Err(ZclError::WrongCommand)
    );
    // A Report Attributes (global frame).
    assert_eq!(
        parse_remote_command(0x0006, &report_frame(1, &[(0x0000, 0x10, vec![1])])),
        Err(ZclError::WrongCommand)
    );
    // A server-to-client cluster command.
    assert_eq!(
        parse_remote_command(0x0006, &[0x09, 0x07, 0x02]),
        Err(ZclError::WrongCommand)
    );
    // A Move without its mode byte.
    assert_eq!(
        parse_remote_command(0x0008, &remote_frame(0x01, &[])),
        Err(ZclError::TooShort)
    );
}

#[test]
fn a_remote_press_is_answered_success_and_an_unknown_cluster_command_unsupported() {
    // Toggle (0x02) from a remote, client to server, default response asked: success (spec 049).
    let press = [0x01, 0x42, 0x02];
    let answer = solite_core::radio::zcl::default_response(0x0006, &press).expect("an answer");
    assert_eq!(answer[2..], [0x0B, 0x02, 0x00]);
    // A command of the same cluster the coordinator does not decode: unsupported (0x81).
    let other = [0x01, 0x43, 0x41];
    let answer = solite_core::radio::zcl::default_response(0x0006, &other).expect("an answer");
    assert_eq!(answer[2..], [0x0B, 0x41, 0x81]);
}

// ---- A shutter's commands (spec 050) ----

#[test]
fn a_shutters_commands_are_up_down_stop_and_go_to_lift_percentage_on_the_window_covering() {
    for (command, id) in [
        (Command::ShutterOpen, 0x00),
        (Command::ShutterClose, 0x01),
        (Command::ShutterStop, 0x02),
    ] {
        assert_eq!(command.frame(0x09), vec![0x01, 0x09, id]);
        assert_eq!((command.cluster(), command.id()), (0x0102, id));
    }
    let go_to = Command::GoToLiftPercentage(75);
    assert_eq!(go_to.frame(0x0A), vec![0x01, 0x0A, 0x05, 75]);
    assert_eq!((go_to.cluster(), go_to.id()), (0x0102, 0x05));
}

#[test]
fn a_setpoint_write_is_a_global_write_attributes_of_0x0012_int16_on_the_thermostat() {
    let write = Command::WriteHeatingSetpoint(2050);
    assert_eq!(
        write.frame(0x0B),
        vec![0x00, 0x0B, 0x02, 0x12, 0x00, 0x29, 0x02, 0x08]
    );
    assert_eq!((write.cluster(), write.id()), (0x0201, 0x02));
}

#[test]
fn a_refused_write_keeps_the_device_s_own_status() {
    use solite_core::radio::zcl::parse_write_attributes_response;
    // Unsupported attribute (0x86) for 0x0012 (spec 051): the code is kept, not 0x01.
    let refused = parse_write_attributes_response(&[0x18, 0x07, 0x04, 0x86, 0x12, 0x00]).unwrap();
    assert!(!refused.written);
    assert_eq!(refused.status, 0x86);
    let written = parse_write_attributes_response(&[0x18, 0x08, 0x04, 0x00]).unwrap();
    assert!(written.written);
    assert_eq!(written.status, 0x00);
}

// ---- Spec 097: cleaned texts, the manufacturer code of a Configure Reporting ----

fn read_response_with(model: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x18, 0x01, 0x01, 0x05, 0x00, 0x00, 0x42, model.len() as u8];
    frame.extend_from_slice(model);
    frame
}

#[test]
fn a_model_text_loses_its_surrounding_spaces_and_trailing_nuls() {
    let mut legrand = b" Connected outlet".to_vec();
    legrand.extend_from_slice(&[0; 14]);
    let mut th01 = b"TH01".to_vec();
    th01.extend_from_slice(&[0; 3]);
    let model = |bytes: &[u8]| {
        solite_core::radio::zcl::parse_read_attributes_response(&read_response_with(bytes))
            .unwrap()
            .string(0x0005)
            .map(str::to_string)
    };
    assert_eq!(model(&legrand).as_deref(), Some("Connected outlet"));
    assert_eq!(model(b"lumi.weather").as_deref(), Some("lumi.weather"));
    assert_eq!(model(&th01).as_deref(), Some("TH01"));
    assert_eq!(model(b"  \0\0 \0\0"), None);
    assert_eq!(model(b"  \0\0"), None);
}

#[test]
fn configure_reporting_with_a_manufacturer_code_has_frame_control_04_and_the_code_before_the_tsn() {
    use solite_core::radio::zcl::configure_reporting_request_with;
    let records = [ReportingRecord {
        attribute: 0x0008,
        data_type: 0x20,
        min_interval: 1,
        max_interval: 300,
        change: Some(1),
    }];
    let with = configure_reporting_request_with(7, &records, Some(0x1021));
    assert_eq!(
        with,
        vec![
            0x04, 0x21, 0x10, 7, 0x06, 0x00, 0x08, 0x00, 0x20, 0x01, 0x00, 0x2C, 0x01, 0x01
        ]
    );
    let without = configure_reporting_request_with(7, &records, None);
    assert_eq!(without, configure_reporting_request(7, &records));
    assert_eq!(without[..3], [0x10, 7, 0x06]);
}
