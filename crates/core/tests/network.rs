//! The network setting and the link chosen at boot (spec 015 R5), and the Ethernet's rules (spec
//! 109).

use std::net::Ipv4Addr;

use solite_core::network::{
    ALIAS, ALIAS_QUERY_MS, Alias, AliasAnswer, AliasStep, Backoff, CABLE_LOST_LINE, CABLE_WAIT_MS,
    Cable, CableTest, ConsoleCommand, EthernetStep, EthernetWatch, Fallback, LINK_DOWN_LINE, Link,
    MAX_CONSOLE_LINE, MAX_SETTING_BYTES, MAX_WIFI_BYTES, NO_ADDRESS_LINE, NO_ADDRESS_RESTART_LINE,
    NO_ADDRESS_YET_LINE, NetworkSetting, Speed, WIFI_RETRY_MAX_MS, WifiRefusal, boot_lines,
    boot_lines_radio, cable_test, choose, clock_set_at_once, connected_line, ethernet_address_line,
    host_name, link_up_line, loaded_line, no_settings_line, parse, parse_console_line,
    refused_line, retry_line, wifi_reason, wifi_settings,
};

#[test]
fn a_valid_link_is_read_without_reason() {
    for (text, setting) in [
        (r#"{"link": "wifi"}"#, NetworkSetting::Wifi),
        (r#"{"link": "ethernet"}"#, NetworkSetting::Ethernet),
        (r#"{"link": "auto"}"#, NetworkSetting::Auto),
        (r#"{"link": "wifi", "x": 1}"#, NetworkSetting::Wifi),
    ] {
        assert_eq!(parse(Some(text)), (setting, None), "{text}");
    }
}

#[test]
fn a_missing_or_wrong_setting_falls_back_to_auto_with_its_reason() {
    let long = " ".repeat(MAX_SETTING_BYTES + 1);
    let cases: Vec<(Option<&str>, Fallback)> = vec![
        (None, Fallback::Missing),
        (Some("{}"), Fallback::Missing),
        (Some(""), Fallback::Empty),
        (Some("  \n "), Fallback::Empty),
        (Some(long.as_str()), Fallback::TooLong),
        (Some("not json"), Fallback::Invalid),
        (Some("null"), Fallback::Invalid),
        (Some(r#"{"link": 5}"#), Fallback::Invalid),
        (Some(r#"{"link": "lte"}"#), Fallback::Unknown("lte".into())),
        (
            Some(r#"{"link": "WiFi"}"#),
            Fallback::Unknown("WiFi".into()),
        ),
    ];
    for (text, reason) in cases {
        assert_eq!(
            parse(text),
            (NetworkSetting::Auto, Some(reason)),
            "{text:?}"
        );
    }
}

#[test]
fn a_setting_of_exactly_the_limit_is_parsed() {
    let padding = " ".repeat(MAX_SETTING_BYTES - r#"{"link":"wifi"}"#.len());
    let text = format!(r#"{{"link":"wifi"}}{padding}"#);
    assert_eq!(text.len(), MAX_SETTING_BYTES);
    assert_eq!(parse(Some(&text)), (NetworkSetting::Wifi, None));
}

#[test]
fn every_reason_has_a_log_line() {
    let (_, reason) = parse(Some(r#"{"link": "WiFi"}"#));
    assert_eq!(
        reason.unwrap().message(),
        r#"network: setting unknown "WiFi", auto"#
    );
    assert_eq!(Fallback::Missing.message(), "network: no setting, auto");
    assert_eq!(Fallback::Empty.message(), "network: setting empty, auto");
    assert_eq!(
        Fallback::Invalid.message(),
        "network: setting invalid, auto"
    );
    assert_eq!(
        Fallback::TooLong.message(),
        "network: setting over 256 bytes, auto"
    );
}

#[test]
fn auto_follows_the_cable_and_the_other_settings_win_over_it() {
    assert_eq!(choose(NetworkSetting::Auto, true), Link::Ethernet);
    assert_eq!(choose(NetworkSetting::Auto, false), Link::Wifi);
    assert_eq!(choose(NetworkSetting::Wifi, true), Link::Wifi);
    assert_eq!(choose(NetworkSetting::Ethernet, false), Link::Ethernet);
}

#[test]
fn the_boot_lines_give_the_reason_then_the_choice() {
    use solite_core::network::boot_lines;
    assert_eq!(
        boot_lines(Some(r#"{"link": "auto"}"#), false),
        ["network: wifi (setting auto), no link started"]
    );
    assert_eq!(
        boot_lines(None, false),
        [
            "network: no setting, auto",
            "network: wifi (setting auto), no link started"
        ]
    );
    assert_eq!(
        boot_lines(Some(r#"{"link": "ethernet"}"#), false),
        ["network: ethernet (setting ethernet), no link started"]
    );
    assert_eq!(
        boot_lines(Some(r#"{"link": "WiFi"}"#), true),
        [
            r#"network: setting unknown "WiFi", auto"#,
            "network: ethernet (setting auto), no link started"
        ]
    );
}

// ---- The Wi-Fi settings (spec 022 R1) ----

const SSID: &str = "Zz-Distinct-Net";
const PASSWORD: &str = "Zq9-distinct-pass";

fn settings_text(ssid: &str, password: &str) -> String {
    format!(r#"{{"ssid":"{ssid}","password":"{password}"}}"#)
}

#[test]
fn a_nominal_wifi_settings_text_is_read() {
    let settings = wifi_settings(r#"{"ssid":"Home","password":"abcdefgh"}"#).unwrap();
    assert_eq!(settings.ssid(), "Home");
    assert_eq!(settings.password(), "abcdefgh");
}

#[test]
fn an_open_network_has_an_empty_password_and_says_so() {
    let settings = wifi_settings(r#"{"ssid":"Cafe","password":""}"#).unwrap();
    assert_eq!(settings.password(), "");
    assert!(loaded_line(&settings).contains("open network"));
}

#[test]
fn a_raw_key_of_64_hex_digits_is_accepted() {
    let key = "0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789";
    assert_eq!(key.len(), 64);
    assert!(wifi_settings(&settings_text("Home", key)).is_ok());
}

#[test]
fn a_missing_wifi_file_has_its_line() {
    assert_eq!(
        no_settings_line(),
        "wifi: no settings (/data/wifi.json missing), no link started: sh scripts/box.sh wifi"
    );
}

#[test]
fn empty_and_blank_wifi_texts_are_refused_as_empty() {
    assert_eq!(wifi_settings(""), Err(WifiRefusal::Empty));
    assert_eq!(wifi_settings(" \n\t "), Err(WifiRefusal::Empty));
}

#[test]
fn a_wifi_text_over_256_bytes_is_refused_as_too_long_before_parsing() {
    // At the bound: parsed; one byte past it: refused as too long.
    let json = r#"{"ssid":"Home","password":"abcdefgh"}"#;
    let exact = format!("{json}{}", " ".repeat(MAX_WIFI_BYTES - json.len()));
    assert_eq!(exact.len(), MAX_WIFI_BYTES);
    assert!(wifi_settings(&exact).is_ok());
    let over = format!("{exact} ");
    assert_eq!(wifi_settings(&over), Err(WifiRefusal::TooLong));
}

#[test]
fn a_wifi_text_that_is_not_an_object_of_two_strings_is_invalid() {
    for text in [
        "not json",
        "[]",
        r#"["ssid","password"]"#,
        r#"{"ssid":5,"password":"abcdefgh"}"#,
        r#"{"ssid":"Home"}"#,
    ] {
        assert_eq!(wifi_settings(text), Err(WifiRefusal::Invalid), "{text}");
    }
}

#[test]
fn an_extra_wifi_field_is_invalid() {
    assert_eq!(
        wifi_settings(r#"{"ssid":"Home","password":"abcdefgh","link":"wifi"}"#),
        Err(WifiRefusal::Invalid)
    );
}

#[test]
fn the_ssid_is_1_to_32_bytes() {
    assert_eq!(
        wifi_settings(&settings_text("", "abcdefgh")),
        Err(WifiRefusal::InvalidSsid)
    );
    assert_eq!(
        wifi_settings(&settings_text(&"a".repeat(33), "abcdefgh")),
        Err(WifiRefusal::InvalidSsid)
    );
    // 16 two-byte characters: 32 bytes.
    let utf8 = "é".repeat(16);
    assert_eq!(utf8.len(), 32);
    assert_eq!(
        wifi_settings(&settings_text(&utf8, "abcdefgh"))
            .unwrap()
            .ssid(),
        utf8
    );
}

#[test]
fn the_password_is_empty_8_to_63_printable_or_64_hex() {
    let bad = |p: &str| wifi_settings(&settings_text("Home", p));
    assert_eq!(bad("abcdefg"), Err(WifiRefusal::InvalidPassword));
    assert_eq!(bad(&"z".repeat(64)), Err(WifiRefusal::InvalidPassword));
    assert!(bad(&"p".repeat(63)).is_ok());
    assert!(bad(&"p".repeat(8)).is_ok());
    assert_eq!(
        wifi_settings("{\"ssid\":\"Home\",\"password\":\"abcdefg\\u0007h\"}"),
        Err(WifiRefusal::InvalidPassword)
    );
}

#[test]
fn neither_debug_nor_any_wifi_line_shows_the_password_or_the_ssid() {
    let settings = wifi_settings(&settings_text(SSID, PASSWORD)).unwrap();
    let lines = [
        format!("{settings:?}"),
        loaded_line(&settings),
        no_settings_line(),
        refused_line(WifiRefusal::InvalidPassword),
        retry_line("wrong password or refused", false, 1000),
        connected_line("192.168.1.20".parse().unwrap(), "solite-a1b2c3", 6, -60),
        format!("{:?}", ConsoleCommand::WifiSet(settings.clone())),
    ];
    for line in lines {
        assert!(!line.contains(PASSWORD), "{line}");
        assert!(!line.contains(SSID), "{line}");
    }
    assert!(format!("{settings:?}").contains("password: 17 characters"));
}

// ---- The link's lines and retries (spec 022 R2) ----

#[test]
fn the_backoff_doubles_up_to_60_seconds_and_resets() {
    let mut backoff = Backoff::new();
    let seconds: Vec<u64> = (0..8).map(|_| backoff.next_delay_ms() / 1000).collect();
    assert_eq!(seconds, [1, 2, 4, 8, 16, 32, 60, 60]);
    assert_eq!(WIFI_RETRY_MAX_MS, 60_000);
    backoff.reset();
    assert_eq!(backoff.next_delay_ms(), 1000);
}

#[test]
fn a_disconnection_code_is_named() {
    assert_eq!(wifi_reason(201), "network not found");
    for code in [15, 202, 204, 2] {
        assert_eq!(wifi_reason(code), "wrong password or refused", "{code}");
    }
    assert_eq!(wifi_reason(200), "beacon lost");
    assert_eq!(wifi_reason(999), "reason 999");
}

#[test]
fn the_retry_line_says_not_connected_before_a_first_connection_and_lost_after() {
    assert_eq!(
        retry_line("network not found", false, 4000),
        "wifi: not connected (network not found), retry in 4 s"
    );
    assert_eq!(
        retry_line("beacon lost", true, 1000),
        "wifi: lost (beacon lost), retry in 1 s"
    );
}

#[test]
fn the_connected_line_names_address_name_channel_and_signal() {
    assert_eq!(
        connected_line("192.168.1.20".parse().unwrap(), "solite-a1b2c3", 6, -61),
        "wifi: connected, address 192.168.1.20, name solite-a1b2c3, channel 6, rssi -61 dBm"
    );
}

#[test]
fn the_radio_image_starts_wifi_for_auto_without_a_cable_and_for_wifi() {
    assert_eq!(
        boot_lines_radio(Some(r#"{"link":"wifi"}"#), Cable::Untested),
        ["network: wifi (setting wifi)"]
    );
    assert_eq!(
        boot_lines_radio(None, Cable::Absent),
        [
            "network: no setting, auto".to_string(),
            "network: wifi (setting auto, no cable)".to_string()
        ]
    );
    for line in boot_lines_radio(Some(r#"{"link":"auto"}"#), Cable::Absent) {
        assert!(!line.contains("no link started"), "{line}");
    }
}

// ---- Ethernet (spec 109) ----

#[test]
fn the_radio_image_starts_ethernet_for_auto_with_a_cable_and_for_ethernet() {
    assert_eq!(
        boot_lines_radio(Some(r#"{"link":"auto"}"#), Cable::Present),
        ["network: ethernet (setting auto, cable)"]
    );
    assert_eq!(
        boot_lines_radio(Some(r#"{"link":"ethernet"}"#), Cable::Untested),
        ["network: ethernet (setting ethernet)"]
    );
    // A cable never moves `wifi` (its PHY is never powered; the line has no cable word).
    assert_eq!(
        boot_lines_radio(Some(r#"{"link":"wifi"}"#), Cable::Present),
        ["network: wifi (setting wifi)"]
    );
    // After a lost-cable restart, `auto` stays on Wi-Fi and says why.
    assert_eq!(
        boot_lines_radio(None, Cable::LostEarlier),
        [
            "network: no setting, auto".to_string(),
            "network: wifi (setting auto, cable lost since the power-on)".to_string()
        ]
    );
}

#[test]
fn the_choice_with_and_without_a_cable_for_each_setting() {
    // The plan's rows: `auto` + cable / no cable; `ethernet` + no cable (waits on Ethernet);
    // `wifi` + cable.
    let radio = |setting: NetworkSetting, cable: Cable| choose(setting, cable.present());
    assert_eq!(radio(NetworkSetting::Auto, Cable::Present), Link::Ethernet);
    assert_eq!(radio(NetworkSetting::Auto, Cable::Absent), Link::Wifi);
    assert_eq!(radio(NetworkSetting::Auto, Cable::LostEarlier), Link::Wifi);
    assert_eq!(
        radio(NetworkSetting::Ethernet, Cable::Untested),
        Link::Ethernet
    );
    assert_eq!(radio(NetworkSetting::Wifi, Cable::Present), Link::Wifi);
}

#[test]
fn only_auto_waits_for_the_cable_and_never_after_a_lost_cable_restart() {
    assert_eq!(
        cable_test(NetworkSetting::Auto, false, false),
        CableTest::Wait
    );
    assert_eq!(
        cable_test(NetworkSetting::Auto, true, false),
        CableTest::Off
    );
    assert_eq!(
        cable_test(NetworkSetting::Ethernet, false, false),
        CableTest::Start
    );
    // `ethernet` keeps its link whatever the mark says: it never restarts for a lost cable.
    assert_eq!(
        cable_test(NetworkSetting::Ethernet, true, false),
        CableTest::Start
    );
    assert_eq!(
        cable_test(NetworkSetting::Wifi, false, false),
        CableTest::Off
    );
    assert_eq!(
        cable_test(NetworkSetting::Wifi, true, false),
        CableTest::Off
    );
    assert_eq!(CABLE_WAIT_MS, 5_000);
}

#[test]
fn the_box_has_one_name_on_both_links_from_the_station_mac() {
    let station = [0x24, 0x0a, 0xc4, 0x3a, 0xbc, 0xde];
    assert_eq!(host_name(station), "solite-3abcde");
    // The ESP32's Ethernet MAC is the station's plus 3: a name read from it would differ, so both
    // links read the station's.
    let ethernet = [0x24, 0x0a, 0xc4, 0x3a, 0xbc, 0xe1];
    assert_ne!(host_name(ethernet), host_name(station));
}

#[test]
fn the_clock_gate_opens_at_once_only_for_wifi_without_settings_or_no_link() {
    assert!(clock_set_at_once(Link::Wifi, false, true));
    assert!(!clock_set_at_once(Link::Wifi, true, true));
    // Ethernet: SNTP runs, the gate waits, with or without Wi-Fi settings stored.
    assert!(!clock_set_at_once(Link::Ethernet, false, true));
    assert!(!clock_set_at_once(Link::Ethernet, true, true));
    // No link started at all: nothing to wait for.
    assert!(clock_set_at_once(Link::Ethernet, true, false));
    assert!(clock_set_at_once(Link::Wifi, true, false));
}

const SECOND: u64 = 1_000;

/// An Ethernet on `auto` with Wi-Fi settings, started at 5 s after a software restart, link up.
fn auto_with_wifi_settings() -> EthernetWatch {
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, true, false, false, 5 * SECOND);
    watch.link(true, 6 * SECOND);
    watch.address();
    watch
}

#[test]
fn a_cable_lost_for_59_s_then_back_restarts_nothing() {
    let mut watch = auto_with_wifi_settings();
    watch.link(false, 100 * SECOND);
    assert_eq!(watch.step(159 * SECOND), EthernetStep::Stay);
    watch.link(true, 159 * SECOND);
    assert_eq!(watch.next_at(), None);
    assert_eq!(watch.step(400 * SECOND), EthernetStep::Stay);
    // Flapping: each loss counts from its own start.
    watch.link(false, 400 * SECOND);
    watch.link(false, 430 * SECOND);
    assert_eq!(watch.step(459 * SECOND), EthernetStep::Stay);
    assert_eq!(watch.next_at(), Some(460 * SECOND));
}

#[test]
fn a_cable_lost_for_60_s_on_auto_with_wifi_settings_asks_for_one_restart() {
    let mut watch = auto_with_wifi_settings();
    watch.link(false, 100 * SECOND);
    assert_eq!(watch.next_at(), Some(160 * SECOND));
    assert_eq!(watch.step(160 * SECOND), EthernetStep::RestartOnWifi);
    // Asked once.
    assert_eq!(watch.step(170 * SECOND), EthernetStep::Stay);
    assert_eq!(watch.next_at(), None);
    assert_eq!(
        CABLE_LOST_LINE,
        "ethernet: no link for 60 s, restarting on Wi-Fi"
    );
}

#[test]
fn a_cable_lost_without_wifi_settings_or_on_ethernet_waits_for_the_cable() {
    for (setting, wifi) in [
        (NetworkSetting::Auto, false),
        (NetworkSetting::Ethernet, true),
        (NetworkSetting::Ethernet, false),
    ] {
        let mut watch = EthernetWatch::new(setting, wifi, false, false, 5 * SECOND);
        watch.link(true, 6 * SECOND);
        watch.address();
        watch.link(false, 100 * SECOND);
        assert_eq!(
            watch.step(10_000 * SECOND),
            EthernetStep::Stay,
            "{setting:?} {wifi}"
        );
        assert_eq!(watch.next_at(), None, "{setting:?} {wifi}");
    }
}

#[test]
fn the_lost_cable_counts_the_link_not_the_address() {
    // The link up with its first address: a lease that is not renewed restarts nothing.
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, true, false, false, 5 * SECOND);
    watch.link(true, 6 * SECOND);
    watch.address();
    assert_eq!(watch.step(1_000 * SECOND), EthernetStep::Stay);
    // A link that never came up counts from its first report down.
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, true, false, false, 5 * SECOND);
    watch.link(false, 5 * SECOND);
    assert_eq!(watch.step(65 * SECOND), EthernetStep::RestartOnWifi);
}

#[test]
fn no_address_in_60_s_at_a_first_install_opens_the_wifi_setup_once() {
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, false, false, true, 5 * SECOND);
    watch.link(true, 6 * SECOND);
    assert_eq!(watch.next_at(), Some(65 * SECOND));
    assert_eq!(watch.step(64 * SECOND), EthernetStep::Stay);
    assert_eq!(watch.step(65 * SECOND), EthernetStep::OpenWifiSetup);
    assert_eq!(watch.step(66 * SECOND), EthernetStep::Stay);
    assert_eq!(
        NO_ADDRESS_LINE,
        "ethernet: no address in 60 s, opening the Wi-Fi setup"
    );
}

#[test]
fn no_address_opens_no_setup_with_an_address_not_a_power_on_ethernet_or_late_and_says_it_once() {
    // An address in time.
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, false, false, true, 5 * SECOND);
    watch.address();
    assert_eq!(watch.step(100 * SECOND), EthernetStep::Stay);
    // Not a power-on, or the choice `ethernet`: waits for DHCP, and says it once.
    for (setting, wifi, power_on) in [
        (NetworkSetting::Auto, false, false),
        (NetworkSetting::Ethernet, false, true),
        (NetworkSetting::Ethernet, true, true),
    ] {
        let mut watch = EthernetWatch::new(setting, wifi, false, power_on, 5 * SECOND);
        assert_eq!(watch.step(64 * SECOND), EthernetStep::Stay, "{setting:?}");
        assert_eq!(watch.next_at(), Some(65 * SECOND), "{setting:?}");
        assert_eq!(
            watch.step(65 * SECOND),
            EthernetStep::NoAddressYet,
            "{setting:?}"
        );
        assert_eq!(watch.step(500 * SECOND), EthernetStep::Stay, "{setting:?}");
        assert_eq!(watch.next_at(), None, "{setting:?}");
    }
    // Outside the first account's 10 minutes after the power-on.
    let late = solite_core::portal::SETUP_WINDOW_MS;
    let mut watch =
        EthernetWatch::new(NetworkSetting::Auto, false, false, true, late - 30 * SECOND);
    assert_eq!(watch.step(late + 30 * SECOND), EthernetStep::NoAddressYet);
    assert_eq!(
        NO_ADDRESS_YET_LINE,
        "ethernet: no address yet after 60 s, DHCP retried"
    );
}

#[test]
fn no_address_in_60_s_on_auto_with_wifi_settings_restarts_onto_wifi_once() {
    // The trap of a first install's fallback: Wi-Fi settings saved, the cable gives no address.
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, true, false, true, 5 * SECOND);
    watch.link(true, 6 * SECOND);
    assert_eq!(watch.next_at(), Some(65 * SECOND));
    assert_eq!(watch.step(64 * SECOND), EthernetStep::Stay);
    assert_eq!(watch.step(65 * SECOND), EthernetStep::RestartNoAddress);
    assert_eq!(watch.step(66 * SECOND), EthernetStep::Stay);
    assert_eq!(watch.next_at(), None);
    assert_eq!(
        NO_ADDRESS_RESTART_LINE,
        "ethernet: no address in 60 s, restarting on Wi-Fi"
    );
    // Also after a software restart (the same mark caps it per power-on).
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, true, false, false, 5 * SECOND);
    assert_eq!(watch.step(65 * SECOND), EthernetStep::RestartNoAddress);
}

#[test]
fn the_ethernet_lines() {
    assert_eq!(
        link_up_line(Some(Speed::Mbps100), Some(true)),
        "ethernet: link up 100M full"
    );
    assert_eq!(
        link_up_line(Some(Speed::Mbps10), Some(false)),
        "ethernet: link up 10M half"
    );
    assert_eq!(link_up_line(None, None), "ethernet: link up ?M ?");
    assert_eq!(
        ethernet_address_line(Ipv4Addr::new(192, 168, 1, 30)),
        "ethernet: address 192.168.1.30"
    );
    assert_eq!(LINK_DOWN_LINE, "ethernet: link down");
}

// ---- The `solite.local` alias (spec 109 R3) ----

#[test]
fn the_alias_is_added_when_nobody_answers_and_moves_with_the_address() {
    let first = Ipv4Addr::new(192, 168, 1, 30);
    let second = Ipv4Addr::new(192, 168, 1, 31);
    let mut alias = Alias::new();
    assert_eq!(alias.on_address(first), AliasStep::Query);
    assert_eq!(
        alias.answered(None, first, "solite-3abcde"),
        AliasAnswer::Add
    );
    assert_eq!(alias.on_address(first), AliasStep::Keep);
    assert_eq!(alias.on_address(second), AliasStep::Move);
    assert_eq!(alias.on_address(second), AliasStep::Keep);
    // The box's own answer is not another device's.
    let mut alias = Alias::new();
    assert_eq!(
        alias.answered(Some(first), first, "solite-3abcde"),
        AliasAnswer::Add
    );
}

#[test]
fn an_alias_taken_by_another_is_dropped_and_the_own_name_kept() {
    let own = Ipv4Addr::new(192, 168, 1, 30);
    let mut alias = Alias::new();
    assert_eq!(alias.on_address(own), AliasStep::Query);
    assert_eq!(
        alias.answered(Some(Ipv4Addr::new(192, 168, 1, 40)), own, "solite-3abcde"),
        AliasAnswer::Taken("mdns: solite.local taken, kept solite-3abcde.local".into())
    );
    // Dropped for the run: never asked again, never moved.
    assert_eq!(
        alias.on_address(Ipv4Addr::new(192, 168, 1, 31)),
        AliasStep::Keep
    );
    assert_eq!((ALIAS, ALIAS_QUERY_MS), ("solite", 2_000));
}

#[test]
fn an_alias_that_could_not_be_added_is_asked_again_at_the_next_address() {
    let own = Ipv4Addr::new(192, 168, 1, 30);
    let mut alias = Alias::new();
    alias.answered(None, own, "solite-3abcde");
    alias.failed();
    assert_eq!(alias.on_address(own), AliasStep::Query);
}

#[test]
fn the_other_images_keep_their_boot_line_byte_for_byte() {
    assert_eq!(
        boot_lines(Some(r#"{"link":"wifi"}"#), false),
        ["network: wifi (setting wifi), no link started"]
    );
}

// ---- The console's lines (spec 022 R3) ----

fn wifi_set_line(total: usize) -> Vec<u8> {
    // `wifi-set ` and a JSON object padded with spaces to `total` bytes in all.
    let json = r#"{"ssid":"Home","password":"abcdefgh"}"#;
    let mut line = format!("wifi-set {json}").into_bytes();
    line.resize(total, b' ');
    line
}

#[test]
fn a_console_line_of_512_bytes_is_read_and_one_of_513_is_too_long() {
    assert_eq!(MAX_CONSOLE_LINE, 512);
    assert_eq!(
        parse_console_line(&vec![b'x'; 512]),
        ConsoleCommand::Unknown
    );
    assert_eq!(
        parse_console_line(&wifi_set_line(512)),
        ConsoleCommand::Refused(WifiRefusal::TooLong)
    );
    assert_eq!(
        parse_console_line(&vec![b'x'; 513]),
        ConsoleCommand::TooLong
    );
    assert_eq!(
        parse_console_line(&wifi_set_line(513)),
        ConsoleCommand::TooLong
    );
}

#[test]
fn an_unknown_command_or_bytes_that_are_not_utf8_are_unknown() {
    assert_eq!(parse_console_line(b"reboot"), ConsoleCommand::Unknown);
    assert_eq!(
        parse_console_line(b"wifi-forget now"),
        ConsoleCommand::Unknown
    );
    assert_eq!(
        parse_console_line(&[0xff, 0xfe, b'x']),
        ConsoleCommand::Unknown
    );
}

#[test]
fn wifi_set_gives_the_settings_with_or_without_a_carriage_return() {
    let expected = wifi_settings(r#"{"ssid":"Home","password":"abcdefgh"}"#).unwrap();
    for line in [
        &b"wifi-set {\"ssid\":\"Home\",\"password\":\"abcdefgh\"}"[..],
        &b"wifi-set {\"ssid\":\"Home\",\"password\":\"abcdefgh\"}\r"[..],
        &b"wifi-set {\"ssid\":\"Home\",\"password\":\"abcdefgh\"}\r\n"[..],
    ] {
        assert_eq!(
            parse_console_line(line),
            ConsoleCommand::WifiSet(expected.clone())
        );
    }
}

#[test]
fn a_wifi_set_that_is_refused_says_why() {
    assert_eq!(
        parse_console_line(br#"wifi-set {"ssid":"Home","password":"short"}"#),
        ConsoleCommand::Refused(WifiRefusal::InvalidPassword)
    );
    assert_eq!(
        parse_console_line(b"wifi-set"),
        ConsoleCommand::Refused(WifiRefusal::Empty)
    );
}

#[test]
fn wifi_forget_alone_forgets() {
    assert_eq!(
        parse_console_line(b"wifi-forget"),
        ConsoleCommand::WifiForget
    );
    assert_eq!(
        parse_console_line(b"wifi-forget\r"),
        ConsoleCommand::WifiForget
    );
}

#[test]
fn an_empty_console_line_is_empty() {
    assert_eq!(parse_console_line(b""), ConsoleCommand::Empty);
    assert_eq!(parse_console_line(b"\r"), ConsoleCommand::Empty);
}

#[test]
fn no_console_command_shows_the_password_or_the_ssid_in_debug() {
    let line = format!("wifi-set {}", settings_text(SSID, PASSWORD));
    let shown = format!("{:?}", parse_console_line(line.as_bytes()));
    assert!(shown.starts_with("WifiSet"), "{shown}");
    assert!(
        !shown.contains(PASSWORD) && !shown.contains(SSID),
        "{shown}"
    );
    let refused = format!(
        "{:?}",
        parse_console_line(format!("wifi-set {}", settings_text(SSID, "short")).as_bytes())
    );
    assert!(!refused.contains(SSID), "{refused}");
}

#[test]
fn the_settings_written_by_the_console_are_read_back_the_same() {
    for text in [
        r#"{"ssid": "a \"quoted\" \\ name", "password": "pass\"word\\1"}"#,
        r#"{"ssid": "Café à l'étage", "password": ""}"#,
        // The longest SSID and password, all of characters that JSON escapes.
        &format!(
            r#"{{"ssid": "{}", "password": "{}"}}"#,
            "\\\"".repeat(32),
            "\\\\".repeat(63)
        ),
    ] {
        let settings = wifi_settings(text).unwrap();
        let written = settings.to_json();
        assert!(written.len() <= MAX_WIFI_BYTES, "{} bytes", written.len());
        assert_eq!(wifi_settings(&written), Ok(settings.clone()), "{text}");
        let value: serde_json::Value = serde_json::from_str(&written).unwrap();
        let mut keys: Vec<&String> = value.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["password", "ssid"]);
    }
}

#[test]
fn pair_alone_asks_for_the_pairing_window() {
    assert_eq!(parse_console_line(b"pair"), ConsoleCommand::Pair);
    assert_eq!(parse_console_line(b"pair\r"), ConsoleCommand::Pair);
    assert_eq!(parse_console_line(b"pair now"), ConsoleCommand::Unknown);
}

#[test]
fn saves_probe_is_read_and_takes_no_argument() {
    assert_eq!(
        parse_console_line(b"saves probe now"),
        ConsoleCommand::Unknown
    );
    assert_eq!(parse_console_line(b"saves  probe"), ConsoleCommand::Unknown);
}

#[test]
fn saves_hold_and_saves_flush_are_read_with_or_without_a_carriage_return() {
    for (line, expected) in [
        (&b"saves hold"[..], ConsoleCommand::SavesHold),
        (b"saves hold\r", ConsoleCommand::SavesHold),
        (b"saves flush", ConsoleCommand::SavesFlush),
        (b"saves flush\r\n", ConsoleCommand::SavesFlush),
        (b"saves probe", ConsoleCommand::SavesProbe),
        (b"saves probe\r", ConsoleCommand::SavesProbe),
    ] {
        assert_eq!(parse_console_line(line), expected, "{line:?}");
    }
}

#[test]
fn saves_alone_or_with_other_words_is_unknown() {
    for line in [
        &b"saves"[..],
        b"saves hold now",
        b"saves stop",
        b"saves  hold",
        b"saves hold ",
        b"SAVES HOLD",
    ] {
        assert_eq!(
            parse_console_line(line),
            ConsoleCommand::Unknown,
            "{line:?}"
        );
    }
    assert_eq!(parse_console_line(b"pair"), ConsoleCommand::Pair);
    assert_eq!(
        parse_console_line(b"wifi-forget"),
        ConsoleCommand::WifiForget
    );
}

#[test]
fn the_console_line_panic_is_the_deliberate_fault_and_nothing_else_is_taken_for_it() {
    assert_eq!(parse_console_line(b"panic\n"), ConsoleCommand::Panic);
    assert_eq!(parse_console_line(b"panic\r\n"), ConsoleCommand::Panic);
    assert_eq!(parse_console_line(b"panic now"), ConsoleCommand::Unknown);
    assert_eq!(parse_console_line(b"Panic"), ConsoleCommand::Unknown);
    assert_eq!(parse_console_line(b"pair"), ConsoleCommand::Pair);
}
