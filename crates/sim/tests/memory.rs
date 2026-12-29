//! The simulated radio's memory file: what a second run finds.

mod support;
use std::fs;
use std::os::unix::fs::PermissionsExt;

use solite_sim::Ncp;
use support::{ONE_SENSOR, joined, measure_lines, scenario, scratch, sim};

#[test]
fn a_second_run_resumes_the_network_knows_the_device_and_sends_its_reports() {
    let dir = scratch();
    let file = dir.join("sim-test.json");
    let mut first = sim(ONE_SENSOR, Some(&file), 1);
    let network = first.start().unwrap();
    assert!(network.formed);
    let events = first.pair(10);
    assert_eq!(joined(&events).len(), 1);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("78563412004B1200"), "{text}");
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "the memory file is for its owner only");
    drop(first);

    // A second run: the same file, a fresh program.
    let mut second = sim(ONE_SENSOR, Some(&file), 1);
    let resumed = second.listen().unwrap();
    assert!(!resumed.formed);
    assert_eq!(resumed.pan_id, network.pan_id);
    assert_eq!(resumed.extended_pan_id, network.extended_pan_id);
    // The device is known: its measures are attributed to its address, and its reporting was
    // kept: the report of the scenario goes through.
    let events = second.poll_for(120_000);
    let lines = measure_lines(&events);
    assert_eq!(
        lines[..3],
        [
            "0x00124B0012345678 temperature 19.52 °C".to_string(),
            "0x00124B0012345678 humidity 54.1 %".to_string(),
            "0x00124B0012345678 battery 100 %".to_string(),
        ]
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_formed_network_in_the_scenario_applies_only_when_there_is_no_file() {
    let dir = scratch();
    let file = dir.join("sim-formed.json");
    let json = ONE_SENSOR.replace("\"none\"", "\"formed\"");
    let mut s = sim(&json, Some(&file), 1);
    let network = s.listen().unwrap();
    assert!(!network.formed);
    assert_eq!(network.pan_id, 0x5A5A);
    assert_eq!(network.extended_pan_id, [0x5A; 8]);
    assert_eq!(network.channel, 15);
    assert!(network.keys.is_none(), "a resumed network has no backup");
    assert!(fs::read_to_string(&file).unwrap().contains("23130"));
    drop(s);

    // With a file, the scenario's network is not looked at: a file with no network wins.
    fs::write(&file, r#"{ "network": null, "devices": [] }"#).unwrap();
    let mut s = sim(&json, Some(&file), 1);
    assert!(matches!(
        s.listen(),
        Err(solite_core::radio::RadioError::NoNetwork)
    ));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_memory_file_that_does_not_parse_or_cannot_be_written_is_an_error_naming_it() {
    let dir = scratch();
    fs::create_dir_all(&dir).unwrap();
    let scenario = scenario(ONE_SENSOR);

    let file = dir.join("sim-bad.json");
    fs::write(&file, "{ not json").unwrap();
    let error = Ncp::from_scenario(&scenario, Some(&file)).err().unwrap();
    assert!(
        error.starts_with(&format!("sim memory: {}: ", file.display())),
        "{error}"
    );

    // A file with an address the format cannot hold is as broken.
    fs::write(
        &file,
        r#"{ "network": null, "devices": [ { "eui64Wire": "zz", "nwk": 1, "joined": true,
        "bound": false, "configured": [], "configuredAttributes": [], "reportsSent": false,
        "relayOn": false, "cieWritten": false, "enrolled": false } ] }"#,
    )
    .unwrap();
    assert!(Ncp::from_scenario(&scenario, Some(&file)).is_err());

    // The folder of the file is a file: the file cannot be read nor written, and nothing runs.
    let blocker = dir.join("blocker");
    fs::write(&blocker, "").unwrap();
    let file = blocker.join("sim-x.json");
    let error = Ncp::from_scenario(&scenario, Some(&file)).err().unwrap();
    assert!(
        error.starts_with(&format!("sim memory: {}: ", file.display())),
        "{error}"
    );

    // A folder that cannot be written to: the radio does not start.
    let locked = dir.join("locked");
    fs::create_dir_all(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let file = locked.join("sim-y.json");
    let error = Ncp::from_scenario(&scenario, Some(&file)).err();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let error = error.expect("a folder that cannot be written is an error");
    // The same with a file that exists (listening): still an error before running.
    let kept = locked.join("sim-z.json");
    fs::write(&kept, r#"{ "network": null, "devices": [] }"#).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let existing = Ncp::from_scenario(&scenario, Some(&kept)).err();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        existing
            .expect("an existing file in a locked folder")
            .contains("cannot write")
    );
    assert!(error.contains("cannot write"), "{error}");
    assert!(error.contains(&file.display().to_string()), "{error}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_save_cut_between_the_delete_and_the_rename_is_recovered_at_the_next_read() {
    let dir = scratch();
    let file = dir.join("sim-cut.json");
    let mut first = sim(ONE_SENSOR, Some(&file), 1);
    first.start().unwrap();
    assert_eq!(joined(&first.pair(10)).len(), 1);
    drop(first);
    // The power went out after the old file was deleted and before the rename: only `.new`.
    let temporary = dir.join("sim-cut.json.new");
    fs::rename(&file, &temporary).unwrap();
    assert!(!file.exists());

    let mut second = sim(ONE_SENSOR, Some(&file), 1);
    let resumed = second.listen().unwrap();
    assert!(
        !resumed.formed,
        "the network of the recovered file is resumed"
    );
    assert!(file.exists() && !temporary.exists());
}

#[test]
fn a_truncated_temporary_file_with_no_memory_file_is_not_promoted() {
    let dir = scratch();
    let file = dir.join("sim-first.json");
    let temporary = dir.join("sim-first.json.tmp");
    fs::create_dir_all(&dir).unwrap();
    // The first save was cut while it wrote: the temporary file holds half a document.
    fs::write(&temporary, "{\"devices\": [").unwrap();

    let mut first = sim(ONE_SENSOR, Some(&file), 1);
    let started = first.start().unwrap();
    assert!(started.formed, "no memory: a new network forms");
    assert!(!temporary.exists(), "the stray temporary file is deleted");
}

// ---- Two-output relays (spec 093) ----

#[test]
fn the_state_of_the_second_output_is_kept_and_a_file_without_it_reads_as_off() {
    use solite_core::radio::CommandTarget;
    use solite_core::radio::zcl::Command;
    let text = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scenarios/relay-duo.json"
    ))
    .unwrap();
    let dir = scratch();
    let file = dir.join("sim-duo.json");
    let mut first = sim(&text, Some(&file), 1);
    first.start().unwrap();
    // The scenario puts output 2 off, then the host switches it on.
    first.pair(60);
    let target = CommandTarget {
        eui64: [0x00, 0x12, 0x4B, 0x00, 0xD0, 0x10, 0x20, 0x40],
        nwk: None,
        endpoint: 2,
    };
    first
        .radio
        .send_command(target, Command::On, 12_000)
        .unwrap();
    first.poll_for(1_000);
    let saved = fs::read_to_string(&file).unwrap();
    assert!(saved.contains("extraEndpoints"), "{saved}");
    drop(first);

    // A second run: output 2 is on, so a toggle puts it off.
    let toggled = |file: &std::path::Path| {
        let mut run = sim(&text, Some(file), 1);
        run.listen().unwrap();
        let nwk = run.ncp.borrow().devices[0].nwk;
        let target = CommandTarget {
            eui64: [0x00, 0x12, 0x4B, 0x00, 0xD0, 0x10, 0x20, 0x40],
            nwk: Some(nwk),
            endpoint: 2,
        };
        run.radio
            .send_command(target, Command::Toggle, 12_000)
            .unwrap();
        let mut lines = measure_lines(&run.poll_for(1_000));
        lines.retain(|l| l.contains("on_off_state"));
        lines
    };
    let lines = toggled(&file);
    assert_eq!(
        lines.last().map(String::as_str),
        Some("0x00124B00D0102040 on_off_state off")
    );

    // A file written before this version has no extra endpoint: output 2 reads as off.
    let mut json: serde_json::Value = serde_json::from_str(&saved).unwrap();
    for device in json["devices"].as_array_mut().unwrap() {
        device.as_object_mut().unwrap().remove("extraEndpoints");
    }
    let old = dir.join("sim-old.json");
    fs::write(&old, json.to_string()).unwrap();
    let lines = toggled(&old);
    assert_eq!(
        lines.last().map(String::as_str),
        Some("0x00124B00D0102040 on_off_state on")
    );
    fs::remove_dir_all(&dir).unwrap();
}
