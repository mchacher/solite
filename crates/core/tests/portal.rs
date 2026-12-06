//! The setup hotspot's rules (spec 101): when it opens and closes, the join and its outcomes, the
//! list of networks, the routes of the setup reach, the captive DNS answer and the simulated
//! Wi-Fi. Time is the portal's own monotonic clock, in milliseconds from the station's start.

use std::net::Ipv4Addr;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use solite_core::api::{Reach, Reply, Request, SetupReply, handle_guarded, handle_setup};
use solite_core::home::Home;
use solite_core::network::{self, JoinError, Link, WifiSettings};
use solite_core::portal::dns;
use solite_core::portal::sim::SimulatedWifi;
use solite_core::portal::{
    self, Action, CloseReason, Event, JoinRefusal, NeverReason, Opening, Portal, ScanRecord,
};

const NAME: &str = "solite-ab12cd";
const S: u64 = 1000;
const SSID: &str = "MyHomeNet";
const PASSWORD: &str = "hunter2hunter2";

fn settings(ssid: &str, password: &str) -> WifiSettings {
    network::wifi_settings(&json!({"ssid": ssid, "password": password}).to_string())
        .expect("valid settings")
}

fn home_net() -> WifiSettings {
    settings(SSID, PASSWORD)
}

/// A portal opened now (no settings), its opening actions taken.
fn open_portal() -> Portal {
    let mut portal = Portal::new(NAME, Opening::Now, 0);
    portal.take_actions();
    portal.take_lines();
    portal
}

/// A portal with stored settings, opened by the fallback at 120 s, its actions taken.
fn fallback_portal() -> Portal {
    let mut portal = Portal::new(NAME, Opening::AfterFallback, 0);
    portal.tick(120 * S);
    portal.take_actions();
    portal.take_lines();
    portal
}

fn record(ssid: &str, rssi: i8, secure: bool) -> ScanRecord {
    ScanRecord {
        ssid: ssid.as_bytes().to_vec(),
        rssi,
        secure,
    }
}

fn status(portal: &Portal, now: u64) -> Value {
    serde_json::to_value(portal.status(now).expect("a status")).unwrap()
}

fn has(actions: &[Action], wanted: &Action) -> bool {
    actions.contains(wanted)
}

fn ip(text: &str) -> Ipv4Addr {
    text.parse().unwrap()
}

// ---- network::join_error, network::ap_ssid ----

#[test]
fn reasons_15_202_204_are_a_wrong_password() {
    for code in [15, 202, 204] {
        assert_eq!(
            network::join_error(code),
            JoinError::WrongPassword,
            "{code}"
        );
    }
}

#[test]
fn reasons_201_210_211_212_are_a_network_not_found() {
    for code in [201, 210, 211, 212] {
        assert_eq!(network::join_error(code), JoinError::NotFound, "{code}");
    }
}

#[test]
fn other_reasons_including_the_boxs_own_leave_are_a_failure() {
    for code in [8, 0, 999] {
        assert_eq!(network::join_error(code), JoinError::Failed, "{code}");
    }
}

#[test]
fn the_hotspots_name_is_the_host_names_digits() {
    assert_eq!(network::ap_ssid("solite-ab12cd"), "Solite-ab12cd");
}

// ---- portal::opening ----

#[test]
fn a_power_on_with_no_settings_opens_now() {
    assert_eq!(portal::opening(Link::Wifi, false, true), Opening::Now);
}

#[test]
fn settings_refused_or_unreadable_count_as_none() {
    // The caller passes `false` for a file that is missing, refused or unreadable.
    for text in [None, Some("{}"), Some("not json")] {
        let usable = text.is_some_and(|t| network::wifi_settings(t).is_ok());
        assert_eq!(portal::opening(Link::Wifi, usable, true), Opening::Now);
    }
}

#[test]
fn a_power_on_with_valid_settings_opens_after_the_fallback() {
    assert_eq!(
        portal::opening(Link::Wifi, true, true),
        Opening::AfterFallback
    );
}

#[test]
fn a_boot_that_is_not_a_power_on_never_opens_and_says_why() {
    let never = Opening::Never(NeverReason::NotPowerOn);
    assert_eq!(portal::opening(Link::Wifi, false, false), never);
    assert_eq!(portal::opening(Link::Wifi, true, false), never);
    assert_eq!(
        portal::never_line(NeverReason::NotPowerOn, false).as_deref(),
        Some("wifi-setup: no hotspot (not a power-on: unplug the box and plug it back in)")
    );
    // With usable settings the box joins its network: nothing to say.
    assert_eq!(portal::never_line(NeverReason::NotPowerOn, true), None);
}

#[test]
fn the_choice_ethernet_never_opens() {
    assert_eq!(
        portal::opening(Link::Ethernet, false, true),
        Opening::Never(NeverReason::Ethernet)
    );
    assert_eq!(portal::never_line(NeverReason::Ethernet, false), None);
}

#[test]
fn the_decision_takes_no_engine_mode_so_the_safe_mode_changes_nothing() {
    // `opening` has no mode in its signature: a box in safe mode gets the answers of a normal one.
    let table = [
        (false, true, Opening::Now),
        (true, true, Opening::AfterFallback),
        (false, false, Opening::Never(NeverReason::NotPowerOn)),
    ];
    for (usable, power_on, expected) in table {
        assert_eq!(portal::opening(Link::Wifi, usable, power_on), expected);
    }
}

// ---- portal::reach_of ----

#[test]
fn a_peer_in_the_hotspots_block_is_the_setup_reach() {
    assert!(portal::reach_of(
        ip("172.31.255.1").into(),
        ip("172.31.255.7").into()
    ));
}

#[test]
fn a_peer_in_the_hotspots_block_on_the_stations_address_is_still_the_setup_reach() {
    assert!(portal::reach_of(
        ip("192.168.1.42").into(),
        ip("172.31.255.7").into()
    ));
}

#[test]
fn a_peer_on_the_home_network_is_not_the_setup_reach() {
    assert!(!portal::reach_of(
        ip("192.168.1.42").into(),
        ip("192.168.1.10").into()
    ));
}

#[test]
fn a_request_addressed_to_the_hotspots_address_is_the_setup_reach() {
    assert!(portal::reach_of(
        ip("172.31.255.1").into(),
        ip("192.168.1.10").into()
    ));
}

fn ip6(text: &str) -> std::net::IpAddr {
    text.parse::<std::net::Ipv6Addr>().unwrap().into()
}

#[test]
fn a_mapped_ipv4_client_on_the_home_network_is_the_home_reach() {
    // The radio image's server is dual-stack: lwIP gives `::ffff:a.b.c.d`.
    assert!(!portal::reach_of(
        ip6("::ffff:192.168.1.42"),
        ip6("::ffff:192.168.1.10")
    ));
    assert!(!portal::reach_of(
        ip("192.168.1.42").into(),
        ip6("::ffff:192.168.1.10")
    ));
}

#[test]
fn a_mapped_ipv4_client_of_the_hotspot_is_the_setup_reach() {
    assert!(portal::reach_of(
        ip6("::ffff:172.31.255.1"),
        ip6("::ffff:172.31.255.7")
    ));
    assert!(portal::reach_of(
        ip6("::ffff:192.168.1.42"),
        ip6("::ffff:172.31.255.7")
    ));
    assert!(portal::reach_of(
        ip6("::ffff:172.31.255.1"),
        ip6("::ffff:192.168.1.10")
    ));
}

#[test]
fn a_real_ipv6_client_fails_closed_into_the_setup_reach() {
    assert!(portal::reach_of(ip("192.168.1.42").into(), ip6("fe80::1")));
    assert!(portal::reach_of(ip6("fe80::2"), ip6("fe80::1")));
}

// ---- Portal (open) ----

#[test]
fn opening_now_gives_the_ap_and_a_scan_and_ten_minutes() {
    let mut portal = Portal::new(NAME, Opening::Now, 0);
    assert_eq!(portal.take_actions(), vec![Action::OpenAp, Action::Scan]);
    let status = status(&portal, 0);
    assert_eq!(status["state"], "open");
    assert_eq!(status["closesIn"], 600);
}

#[test]
fn the_fallback_opens_at_120_seconds_and_not_before() {
    let mut portal = Portal::new(NAME, Opening::AfterFallback, 0);
    portal.tick(119_999);
    assert!(portal.take_actions().is_empty());
    assert!(portal.status(119_999).is_none());
    portal.tick(120_000);
    let actions = portal.take_actions();
    assert!(has(&actions, &Action::OpenAp));
    assert_eq!(status(&portal, 120_000)["closesIn"], 480);
}

#[test]
fn the_stored_network_joined_before_the_fallback_means_it_never_opens() {
    let mut portal = Portal::new(NAME, Opening::AfterFallback, 0);
    portal.on_event(Event::StoredJoined, 60 * S);
    for t in [120 * S, 300 * S, 700 * S] {
        portal.tick(t);
        assert!(portal.take_actions().is_empty());
    }
    assert!(portal.status(300 * S).is_none());
}

#[test]
fn the_stored_network_joined_after_the_ap_opened_closes_it() {
    let mut portal = fallback_portal();
    portal.on_event(Event::StoredJoined, 150 * S);
    assert_eq!(
        portal.take_actions(),
        vec![Action::CloseAp(CloseReason::StoredJoined)]
    );
    assert!(portal.status(150 * S).is_none());
}

#[test]
fn the_stored_network_joined_while_a_phone_is_on_the_page_closes_at_once() {
    let mut portal = fallback_portal();
    portal.on_event(Event::PhoneJoined, 130 * S);
    portal.take_actions();
    portal.on_event(Event::StoredJoined, 140 * S);
    assert!(has(
        &portal.take_actions(),
        &Action::CloseAp(CloseReason::StoredJoined)
    ));
    // Unreachable afterwards: the status is gone, the routes answer 404.
    assert!(portal.status(141 * S).is_none());
}

// ---- Portal (window) ----

#[test]
fn with_no_phone_the_window_closes_at_600_seconds() {
    let mut portal = open_portal();
    portal.tick(599 * S);
    assert!(portal.take_actions().is_empty());
    portal.tick(600 * S);
    assert_eq!(
        portal.take_actions(),
        vec![Action::CloseAp(CloseReason::Time)]
    );
}

#[test]
fn a_join_that_started_before_the_window_ends_is_let_finish_then_lingers() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 590 * S).unwrap();
    portal.take_actions();
    portal.tick(600 * S);
    assert!(portal.take_actions().is_empty());
    // The page must not read a closed hotspot while the join runs.
    assert!(portal.status(600 * S).unwrap().closes_in > 0);
    portal.on_event(Event::Joined(ip("192.168.1.42")), 610 * S);
    let actions = portal.take_actions();
    assert!(actions.iter().any(|a| matches!(a, Action::Save(_))));
    portal.tick(729 * S);
    assert!(portal.take_actions().is_empty());
    portal.tick(730 * S);
    assert_eq!(
        portal.take_actions(),
        vec![Action::CloseAp(CloseReason::Joined)]
    );
}

#[test]
fn a_join_that_fails_after_the_window_closes_it_right_after() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 590 * S).unwrap();
    portal.take_actions();
    portal.tick(620 * S);
    assert_eq!(
        portal.take_actions(),
        vec![Action::CloseAp(CloseReason::Time)]
    );
}

// ---- Portal (join) ----

#[test]
fn a_valid_join_pauses_the_stored_network_and_joins() {
    let mut portal = fallback_portal();
    portal.request_join(home_net(), 130 * S).unwrap();
    let actions = portal.take_actions();
    assert_eq!(actions[0], Action::PauseStored);
    assert!(matches!(&actions[1], Action::Join(s) if s.ssid() == SSID));
    assert_eq!(status(&portal, 130 * S)["state"], "joining");
    // With no stored network there is nothing to pause.
    let mut portal = open_portal();
    portal.request_join(home_net(), 5 * S).unwrap();
    let actions = portal.take_actions();
    assert_eq!(actions.len(), 1);
    assert!(matches!(&actions[0], Action::Join(_)));
}

#[test]
fn joined_saves_and_starts_the_clock_and_lingers() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.take_actions();
    portal.on_event(Event::Associated, 11 * S);
    portal.on_event(Event::Joined(ip("192.168.1.42")), 12 * S);
    let actions = portal.take_actions();
    assert!(matches!(&actions[0], Action::Save(s) if s.ssid() == SSID && s.password() == PASSWORD));
    assert_eq!(actions[1], Action::StartSntp);
    let joined = status(&portal, 12 * S);
    assert_eq!(joined["state"], "joined");
    assert_eq!(joined["address"], "192.168.1.42");
    assert_eq!(joined["saved"], false);
    portal.on_event(Event::SaveResult(true), 12 * S);
    assert_eq!(status(&portal, 13 * S)["saved"], true);
    portal.tick(131 * S);
    assert!(portal.take_actions().is_empty());
    portal.tick(132 * S);
    assert_eq!(
        portal.take_actions(),
        vec![Action::CloseAp(CloseReason::Joined)]
    );
}

#[test]
fn a_failed_save_is_joined_all_the_same_and_still_closes() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.on_event(Event::Joined(ip("192.168.1.42")), 12 * S);
    portal.take_actions();
    portal.on_event(Event::SaveResult(false), 12 * S);
    let after = status(&portal, 13 * S);
    assert_eq!(after["state"], "joined");
    assert_eq!(after["saved"], false);
    assert_eq!(after["address"], "192.168.1.42");
    portal.tick(132 * S);
    assert_eq!(
        portal.take_actions(),
        vec![Action::CloseAp(CloseReason::Joined)]
    );
}

#[test]
fn an_address_in_the_hotspots_block_saves_then_closes_at_once() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.take_actions();
    portal.on_event(Event::Joined(ip("172.31.255.7")), 12 * S);
    let actions = portal.take_actions();
    let save = actions.iter().position(|a| matches!(a, Action::Save(_)));
    let close = actions
        .iter()
        .position(|a| *a == Action::CloseAp(CloseReason::Joined));
    assert!(
        save.is_some() && close.is_some() && save < close,
        "{actions:?}"
    );
    // The save's result is still taken after the close.
    portal.on_event(Event::SaveResult(true), 13 * S);
}

#[test]
fn one_disconnection_does_not_end_the_attempt() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.on_event(Event::Disconnected(15), 12 * S);
    assert_eq!(status(&portal, 12 * S)["state"], "joining");
    portal.on_event(Event::Joined(ip("192.168.1.42")), 14 * S);
    assert_eq!(status(&portal, 14 * S)["state"], "joined");
}

#[test]
fn two_disconnections_with_a_wrong_password_fail_with_nothing_saved() {
    let mut portal = fallback_portal();
    portal.request_join(home_net(), 130 * S).unwrap();
    portal.take_actions();
    portal.on_event(Event::Disconnected(202), 132 * S);
    portal.on_event(Event::Disconnected(202), 134 * S);
    let failed = status(&portal, 134 * S);
    assert_eq!(failed["state"], "failed");
    assert_eq!(failed["error"], "wrongPassword");
    assert_eq!(failed["saved"], false);
    let actions = portal.take_actions();
    assert!(!actions.iter().any(|a| matches!(a, Action::Save(_))));
    assert_eq!(actions, vec![Action::ResumeStored]);
}

#[test]
fn two_disconnections_with_no_ap_found_say_not_found() {
    let mut portal = open_portal();
    portal
        .request_join(settings("Far-Away", ""), 10 * S)
        .unwrap();
    portal.on_event(Event::Disconnected(201), 12 * S);
    portal.on_event(Event::Disconnected(201), 14 * S);
    assert_eq!(status(&portal, 14 * S)["error"], "notFound");
}

#[test]
fn associated_with_no_address_for_30_seconds_says_no_address() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.on_event(Event::Associated, 12 * S);
    portal.tick(39_999);
    assert_eq!(status(&portal, 39_999)["state"], "joining");
    portal.tick(40 * S);
    let failed = status(&portal, 40 * S);
    assert_eq!(failed["state"], "failed");
    assert_eq!(failed["error"], "noAddress");
}

#[test]
fn no_event_for_30_seconds_and_never_associated_is_a_plain_failure() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.tick(40 * S);
    assert_eq!(status(&portal, 40 * S)["error"], "failed");
}

#[test]
fn a_join_while_joining_is_refused() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 10 * S).unwrap();
    assert_eq!(
        portal.request_join(home_net(), 11 * S),
        Err(JoinRefusal::InProgress)
    );
}

#[test]
fn a_join_after_joined_is_refused() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.on_event(Event::Joined(ip("192.168.1.42")), 12 * S);
    assert_eq!(
        portal.request_join(home_net(), 13 * S),
        Err(JoinRefusal::AlreadyJoined)
    );
}

#[test]
fn a_new_join_after_a_failure_clears_the_error_and_can_succeed() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.tick(40 * S);
    assert_eq!(status(&portal, 40 * S)["error"], "failed");
    portal.request_join(home_net(), 41 * S).unwrap();
    assert_eq!(status(&portal, 41 * S)["error"], Value::Null);
    portal.on_event(Event::Joined(ip("192.168.1.42")), 43 * S);
    let joined = status(&portal, 43 * S);
    assert_eq!(joined["state"], "joined");
    assert_eq!(joined["error"], Value::Null);
}

// ---- Portal (stored) ----

#[test]
fn a_phone_on_the_hotspot_pauses_the_stored_network_until_it_leaves() {
    let mut portal = fallback_portal();
    portal.on_event(Event::PhoneJoined, 130 * S);
    assert_eq!(portal.take_actions(), vec![Action::PauseStored]);
    portal.on_event(Event::PhoneLeft, 140 * S);
    assert_eq!(portal.take_actions(), vec![Action::ResumeStored]);
}

// ---- Portal (scan) ----

#[test]
fn the_list_keeps_20_one_per_name_sorted_and_drops_hidden_and_bad_names() {
    let mut portal = open_portal();
    let mut records: Vec<ScanRecord> = (0..22)
        .map(|i| record(&format!("net{i:02}"), -40 - i, i % 2 == 0))
        .collect();
    // A mesh node: the same name, weaker and unsecured; the strong one stays.
    records.push(record("net00", -90, false));
    // A hidden one and a name that is not UTF-8.
    records.push(record("", -30, true));
    records.push(ScanRecord {
        ssid: vec![0xFF, 0xFE, b'x'],
        rssi: -31,
        secure: true,
    });
    assert_eq!(records.len(), 25);
    portal.on_event(Event::ScanDone(records), 2 * S);
    let (list, scanning) = portal.networks();
    assert!(!scanning);
    assert_eq!(list.len(), 20);
    let mut names: Vec<&str> = list.iter().map(|n| n.ssid.as_str()).collect();
    assert!(!names.contains(&"") && !names.contains(&"net20") && !names.contains(&"net21"));
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 20, "one per name");
    let net00 = list.iter().find(|n| n.ssid == "net00").unwrap();
    assert!(net00.secure, "the strongest net00 is kept");
    for pair in list.windows(2) {
        assert!(
            pair[0].signal > pair[1].signal
                || (pair[0].signal == pair[1].signal && pair[0].ssid < pair[1].ssid),
            "{pair:?}"
        );
    }
}

#[test]
fn the_signal_is_four_bars_at_minus_55_and_none_below_minus_85() {
    let mut portal = open_portal();
    let rssi = [-55, -56, -65, -75, -85, -86];
    let records = rssi
        .iter()
        .map(|dbm| record(&format!("n{}", -dbm), *dbm, true))
        .collect();
    portal.on_event(Event::ScanDone(records), 2 * S);
    let (list, _) = portal.networks();
    let bars: Vec<(i16, u8)> = rssi
        .iter()
        .map(|dbm| {
            let name = format!("n{}", -dbm);
            (
                *dbm as i16,
                list.iter().find(|n| n.ssid == name).unwrap().signal,
            )
        })
        .collect();
    assert_eq!(
        bars,
        vec![(-55, 4), (-56, 3), (-65, 3), (-75, 2), (-85, 1), (-86, 0)]
    );
}

#[test]
fn a_second_refresh_within_10_seconds_keeps_the_list_and_scans_once() {
    let mut portal = open_portal();
    portal.on_event(Event::ScanDone(vec![record("Home", -50, true)]), S);
    portal.request_scan(11 * S);
    portal.request_scan(15 * S);
    let actions = portal.take_actions();
    assert_eq!(actions, vec![Action::Scan]);
    assert_eq!(
        portal.networks().0.len(),
        1,
        "the list is kept while it runs"
    );
    assert!(portal.networks().1, "scanning");
    // Done, then another one inside the interval: refused.
    portal.on_event(Event::ScanDone(vec![record("Home", -50, true)]), 12 * S);
    portal.request_scan(15 * S);
    assert!(portal.take_actions().is_empty());
}

#[test]
fn a_refresh_while_joining_is_refused() {
    let mut portal = open_portal();
    portal.request_join(home_net(), 20 * S).unwrap();
    portal.take_actions();
    portal.request_scan(30 * S);
    assert!(portal.take_actions().is_empty());
}

// ---- Portal (log) ----

#[test]
fn the_debug_of_the_portal_holds_neither_the_name_nor_the_password() {
    let mut portal = open_portal();
    portal.on_event(Event::ScanDone(vec![record("Neighbour-Net", -50, true)]), S);
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.on_event(Event::Joined(ip("192.168.1.42")), 12 * S);
    let actions = portal.take_actions();
    let shown = format!("{portal:?} {actions:?}");
    assert!(
        !shown.contains(SSID) && !shown.contains(PASSWORD),
        "{shown}"
    );
    assert!(!shown.contains("Neighbour-Net"), "{shown}");
}

#[test]
fn every_line_the_portal_gives_is_as_written_and_names_no_network() {
    let mut portal = Portal::new(NAME, Opening::Now, 0);
    portal.on_event(Event::PhoneJoined, 5 * S);
    portal.on_event(Event::PhoneLeft, 6 * S);
    portal.on_event(Event::PhoneJoined, 7 * S);
    portal.request_join(home_net(), 10 * S).unwrap();
    portal.on_event(Event::Joined(ip("192.168.1.42")), 12 * S);
    portal.on_event(Event::SaveResult(true), 12 * S);
    portal.tick(132 * S);
    let lines = portal.take_lines();
    assert_eq!(
        lines,
        vec![
            "wifi-setup: hotspot Solite-ab12cd open, closes in 600 s",
            "wifi-setup: a phone joined",
            "wifi-setup: the phone left",
            "wifi-setup: a phone joined",
            "wifi-setup: settings saved",
            "wifi-setup: hotspot closed (joined)",
        ]
    );
    for line in &lines {
        assert!(!line.contains(SSID) && !line.contains(PASSWORD), "{line}");
    }
    // The other close reasons and the DNS line.
    let mut timed = Portal::new(NAME, Opening::Now, 0);
    timed.tick(600 * S);
    assert!(
        timed
            .take_lines()
            .contains(&"wifi-setup: hotspot closed (time)".to_string())
    );
    let mut stored = Portal::new(NAME, Opening::AfterFallback, 0);
    stored.tick(120 * S);
    stored.on_event(Event::StoredJoined, 130 * S);
    assert!(
        stored
            .take_lines()
            .contains(&"wifi-setup: hotspot closed (stored network joined)".to_string())
    );
    assert_eq!(
        portal::no_dns_line("out of sockets"),
        "wifi-setup: no captive DNS (out of sockets), the page is at http://172.31.255.1/"
    );
}

// ---- Portal (actions) ----

#[test]
fn a_pending_save_is_never_lost_and_a_newer_action_replaces_only_its_kind() {
    let mut portal = fallback_portal();
    portal.request_join(home_net(), 130 * S).unwrap();
    portal.on_event(Event::Joined(ip("192.168.1.42")), 132 * S);
    // The firmware has not taken the actions yet: more happens.
    portal.on_event(Event::ScanDone(vec![]), 133 * S);
    portal.tick(134 * S);
    portal.tick(135 * S);
    let actions = portal.take_actions();
    assert_eq!(
        actions
            .iter()
            .filter(|a| matches!(a, Action::Save(_)))
            .count(),
        1
    );
    // Scan and resume: once each, whatever the number of requests.
    let mut portal = fallback_portal();
    portal.on_event(Event::ScanDone(vec![]), 129 * S);
    portal.on_event(Event::PhoneJoined, 130 * S);
    portal.on_event(Event::PhoneLeft, 131 * S);
    portal.on_event(Event::PhoneJoined, 132 * S);
    portal.on_event(Event::PhoneLeft, 133 * S);
    portal.request_scan(140 * S);
    portal.request_scan(141 * S);
    let actions = portal.take_actions();
    assert_eq!(
        actions.iter().filter(|a| **a == Action::Scan).count(),
        1,
        "{actions:?}"
    );
    assert_eq!(
        actions
            .iter()
            .filter(|a| **a == Action::ResumeStored)
            .count(),
        1,
        "{actions:?}"
    );
    assert!(!actions.contains(&Action::PauseStored));
}

// ---- Portal (status) ----

#[test]
fn closes_in_and_window_left_count_down_and_the_linger_is_its_own() {
    let mut portal = open_portal();
    let open = status(&portal, 100 * S);
    assert_eq!(
        (open["closesIn"].as_u64(), open["windowLeft"].as_u64()),
        (Some(500), Some(500))
    );
    portal.request_join(home_net(), 195 * S).unwrap();
    portal.on_event(Event::Joined(ip("192.168.1.42")), 200 * S);
    let joined = status(&portal, 200 * S);
    assert_eq!(
        (joined["closesIn"].as_u64(), joined["windowLeft"].as_u64()),
        (Some(120), Some(400))
    );
}

// ---- portal::routes (through handle_setup) ----

fn portal_mutex() -> Mutex<Portal> {
    Mutex::new(open_portal())
}

struct Call<'a> {
    method: &'a str,
    path: &'a str,
    host: Option<&'a str>,
    content_type: Option<&'a str>,
    body: &'a [u8],
}

fn get(path: &str) -> Call<'_> {
    Call {
        method: "GET",
        path,
        host: Some("172.31.255.1"),
        content_type: None,
        body: b"",
    }
}

fn post<'a>(body: &'a [u8]) -> Call<'a> {
    Call {
        method: "POST",
        path: "/api/v1/system/wifi",
        host: Some("172.31.255.1"),
        content_type: Some("application/json"),
        body,
    }
}

fn setup_call(portal: &Mutex<Portal>, call: &Call, now: u64) -> SetupReply {
    handle_setup(
        portal,
        &Request {
            method: call.method,
            path: call.path,
            host: call.host,
            port: 80,
            reach: Reach::Setup { name: NAME },
            content_type: call.content_type,
            authorization: None,
            content_length: Some(call.body.len() as u64),
            body: call.body,
        },
        now,
    )
}

/// (status, body as JSON or Null) of a whole answer.
fn answer(reply: SetupReply) -> (u16, Value) {
    match reply {
        SetupReply::Reply(Reply::Whole(response)) => (
            response.status,
            response
                .body
                .map_or(Value::Null, |t| serde_json::from_str(&t).unwrap()),
        ),
        other => panic!("expected a whole answer, got {other:?}"),
    }
}

fn redirect(reply: SetupReply) -> String {
    match reply {
        SetupReply::Redirect(location) => location,
        other => panic!("expected a redirect, got {other:?}"),
    }
}

fn error_of(reply: SetupReply) -> (u16, String) {
    let (status, body) = answer(reply);
    (status, body["error"].as_str().unwrap_or("").to_string())
}

const PAGE: &str = "http://172.31.255.1/wifi.html";

#[test]
fn the_status_route_gives_every_field() {
    let portal = portal_mutex();
    let (status, body) = answer(setup_call(&portal, &get("/api/v1/system/wifi"), 0));
    assert_eq!(status, 200);
    assert_eq!(
        body,
        json!({"state": "open", "error": null, "name": NAME, "address": null,
               "saved": false, "closesIn": 600, "windowLeft": 600})
    );
}

#[test]
fn the_networks_route_gives_the_list_and_a_refresh_starts_a_scan() {
    let portal = portal_mutex();
    portal
        .lock()
        .unwrap()
        .on_event(Event::ScanDone(vec![record("Home", -50, true)]), S);
    let (status, body) = answer(setup_call(
        &portal,
        &get("/api/v1/system/wifi/networks"),
        2 * S,
    ));
    assert_eq!(status, 200);
    assert_eq!(
        body,
        json!({"networks": [{"ssid": "Home", "signal": 4, "secure": true}], "scanning": false})
    );
    let (_, body) = answer(setup_call(
        &portal,
        &get("/api/v1/system/wifi/networks?refresh=true"),
        20 * S,
    ));
    assert_eq!(body["scanning"], true);
}

#[test]
fn a_valid_post_is_202_and_joining() {
    let portal = portal_mutex();
    let body = json!({"ssid": SSID, "password": PASSWORD}).to_string();
    let (status, answer) = answer(setup_call(&portal, &post(body.as_bytes()), 5 * S));
    assert_eq!(status, 202);
    assert_eq!(answer["state"], "joining");
}

#[test]
fn a_bad_post_body_is_a_400_with_the_field_named() {
    let long_ssid = "s".repeat(33);
    let non_hex = "g".repeat(64);
    let cases: [(String, &str); 6] = [
        (
            json!({"ssid": long_ssid, "password": ""}).to_string(),
            "Invalid field: ssid",
        ),
        (
            json!({"ssid": "a", "password": "short"}).to_string(),
            "Invalid field: password",
        ),
        (
            json!({"ssid": "a", "password": non_hex}).to_string(),
            "Invalid field: password",
        ),
        (
            json!({"ssid": "a", "password": "", "x": 1}).to_string(),
            "Unknown field: x",
        ),
        (
            json!({"password": "abcdefgh"}).to_string(),
            "Missing field: ssid",
        ),
        ("not json".to_string(), "Invalid JSON"),
    ];
    for (body, message) in cases {
        let portal = portal_mutex();
        let (status, text) = error_of(setup_call(&portal, &post(body.as_bytes()), 5 * S));
        assert_eq!((status, text.as_str()), (400, message), "{body}");
        // Nothing started.
        assert_eq!(status_state(&portal, 6 * S), "open");
    }
}

fn status_state(portal: &Mutex<Portal>, now: u64) -> String {
    portal
        .lock()
        .unwrap()
        .status(now)
        .unwrap()
        .state
        .to_string()
}

#[test]
fn a_post_without_json_content_type_is_415_and_a_big_body_is_413() {
    let portal = portal_mutex();
    let body = json!({"ssid": "a", "password": ""}).to_string();
    let mut call = post(body.as_bytes());
    call.content_type = None;
    assert_eq!(error_of(setup_call(&portal, &call, 5 * S)).0, 415);
    call.content_type = Some("text/plain");
    assert_eq!(error_of(setup_call(&portal, &call, 5 * S)).0, 415);
    let big = vec![b' '; 2048];
    assert_eq!(error_of(setup_call(&portal, &post(&big), 5 * S)).0, 413);
}

#[test]
fn a_post_while_joining_or_after_joined_is_409() {
    let portal = portal_mutex();
    let body = json!({"ssid": SSID, "password": PASSWORD}).to_string();
    assert_eq!(
        answer(setup_call(&portal, &post(body.as_bytes()), 5 * S)).0,
        202
    );
    assert_eq!(
        error_of(setup_call(&portal, &post(body.as_bytes()), 6 * S)),
        (409, "Join in progress".to_string())
    );
    portal
        .lock()
        .unwrap()
        .on_event(Event::Joined(ip("192.168.1.42")), 8 * S);
    assert_eq!(
        error_of(setup_call(&portal, &post(body.as_bytes()), 9 * S)),
        (409, "Already joined".to_string())
    );
}

// ---- api (setup reach) ----

#[test]
fn every_home_route_is_403_in_the_setup_reach_with_or_without_a_token() {
    let portal = portal_mutex();
    for (method, path) in [
        ("GET", "/api/v1/zones"),
        ("POST", "/api/v1/auth/setup"),
        ("POST", "/api/v1/system/factory-reset"),
        ("GET", "/api/v1/backup"),
        ("GET", "/api/v1/system/wifi/other"),
        ("DELETE", "/api/v1/system/wifi"),
    ] {
        for token in [None, Some("Bearer a-valid-looking-token")] {
            let reply = handle_setup(
                &portal,
                &Request {
                    method,
                    path,
                    host: Some("172.31.255.1"),
                    port: 80,
                    reach: Reach::Setup { name: NAME },
                    content_type: Some("application/json"),
                    authorization: token,
                    content_length: Some(2),
                    body: b"{}",
                },
                5 * S,
            );
            assert_eq!(
                error_of(reply),
                (403, "Wi-Fi setup only".to_string()),
                "{method} {path}"
            );
        }
    }
    // Nothing started by the refused calls.
    assert_eq!(status_state(&portal, 6 * S), "open");
}

#[test]
fn the_root_and_the_index_on_the_boxs_host_redirect_to_the_page() {
    let portal = portal_mutex();
    assert_eq!(redirect(setup_call(&portal, &get("/"), 0)), PAGE);
    assert_eq!(redirect(setup_call(&portal, &get("/index.html"), 0)), PAGE);
}

#[test]
fn the_redirect_goes_to_the_portals_own_address_whatever_the_host_says() {
    let portal = portal_mutex();
    for host in [
        "solite-ab12cd.lan",
        "172.31.255.1",
        "127.0.0.1",
        "localhost",
    ] {
        let mut call = get("/");
        call.host = Some(host);
        assert_eq!(redirect(setup_call(&portal, &call, 0)), PAGE, "{host}");
    }
    // The Mac host's own address, when it is given one.
    portal.lock().unwrap().set_address("127.0.0.1:8080".into());
    let mut call = get("/");
    call.host = Some("solite-ab12cd.lan");
    assert_eq!(
        redirect(setup_call(&portal, &call, 0)),
        "http://127.0.0.1:8080/wifi.html"
    );
}

#[test]
fn a_body_nested_deeper_than_the_valid_one_is_refused_before_it_is_parsed() {
    let portal = portal_mutex();
    let deep = format!(r#"{{"ssid":{}1{}}}"#, "[".repeat(120), "]".repeat(120));
    assert_eq!(
        error_of(setup_call(&portal, &post(deep.as_bytes()), 5 * S)),
        (400, "Invalid JSON".to_string())
    );
    // Braces inside a string are no nesting: a password may hold them.
    let body = json!({"ssid": "a", "password": "{{{{{{{{[[[[[[[["}).to_string();
    assert_eq!(
        answer(setup_call(&portal, &post(body.as_bytes()), 5 * S)).0,
        202
    );
}

#[test]
fn a_captive_probe_of_another_host_redirects_to_the_page() {
    let portal = portal_mutex();
    let mut apple = get("/hotspot-detect.html");
    apple.host = Some("captive.apple.com");
    assert_eq!(redirect(setup_call(&portal, &apple, 0)), PAGE);
    let mut android = get("/generate_204");
    android.host = Some("connectivitycheck.gstatic.com");
    assert_eq!(redirect(setup_call(&portal, &android, 0)), PAGE);
}

#[test]
fn the_page_and_an_asset_are_files_on_the_boxs_host_or_its_name() {
    let portal = portal_mutex();
    for host in ["172.31.255.1", "solite-ab12cd.lan", "solite-ab12cd"] {
        for path in ["/wifi.html", "/assets/wifi-abc123.js"] {
            let mut call = get(path);
            call.host = Some(host);
            match setup_call(&portal, &call, 0) {
                SetupReply::Reply(Reply::Static(file)) => {
                    assert!(file.path == "wifi.html" || file.path.starts_with("assets/"));
                }
                other => panic!("{host} {path}: {other:?}"),
            }
        }
    }
}

#[test]
fn an_unknown_path_and_the_favicon_are_404_on_the_boxs_host() {
    let portal = portal_mutex();
    for path in ["/nothing-here", "/favicon.ico"] {
        assert_eq!(
            error_of(setup_call(&portal, &get(path), 0)),
            (404, "Not found".to_string())
        );
    }
}

#[test]
fn a_foreign_host_that_is_not_a_get_is_403_and_no_host_is_the_boxs_own() {
    let portal = portal_mutex();
    let mut post_x = get("/x");
    post_x.method = "POST";
    post_x.host = Some("example.com");
    assert_eq!(
        error_of(setup_call(&portal, &post_x, 0)),
        (403, "Wi-Fi setup only".to_string())
    );
    let mut head = get("/");
    head.method = "HEAD";
    head.host = Some("example.com");
    assert_eq!(error_of(setup_call(&portal, &head, 0)).0, 403);
    let mut no_host = get("/");
    no_host.host = None;
    assert_eq!(redirect(setup_call(&portal, &no_host, 0)), PAGE);
}

#[test]
fn the_homes_router_given_a_setup_request_refuses_it() {
    let home = Mutex::new(Home::new(1_795_252_323_120));
    let mut random = |buffer: &mut [u8]| {
        buffer.fill(1);
        Ok(())
    };
    let reply = handle_guarded(
        &home,
        &Request {
            method: "GET",
            path: "/api/v1/zones",
            host: Some("172.31.255.1"),
            port: 80,
            reach: Reach::Setup { name: NAME },
            content_type: None,
            authorization: None,
            content_length: Some(0),
            body: b"",
        },
        1_795_252_323_120,
        &mut random,
    );
    match reply {
        Reply::Whole(response) => {
            assert_eq!(response.status, 403);
            assert!(response.body.unwrap().contains("Wi-Fi setup only"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_setup_routes_never_wait_for_the_homes_lock() {
    let home = Arc::new(Mutex::new(Home::new(1_795_252_323_120)));
    let portal = Arc::new(portal_mutex());
    // The test holds the home's lock for the whole call.
    let _held = home.lock().unwrap();
    let (sender, receiver) = mpsc::channel();
    let (portal_in, home_in) = (Arc::clone(&portal), Arc::clone(&home));
    thread::spawn(move || {
        let status = answer(setup_call(&portal_in, &get("/api/v1/system/wifi"), 0)).0;
        // And the home's router refuses before it takes the lock.
        let mut random = |buffer: &mut [u8]| {
            buffer.fill(1);
            Ok(())
        };
        let refused = handle_guarded(
            &home_in,
            &Request {
                method: "GET",
                path: "/api/v1/zones",
                host: None,
                port: 80,
                reach: Reach::Setup { name: NAME },
                content_type: None,
                authorization: None,
                content_length: Some(0),
                body: b"",
            },
            0,
            &mut random,
        );
        let _ = sender.send((status, matches!(refused, Reply::Whole(_))));
    });
    let (status, refused) = receiver
        .recv_timeout(Duration::from_millis(100))
        .expect("answered while the home is held");
    assert_eq!(status, 200);
    assert!(refused);
}

// ---- api (static) ----

#[test]
fn wifi_html_is_served_in_the_home_reaches_and_never_cached() {
    use solite_core::api::static_files::cache_control;
    use solite_core::api::{StaticFile, handle_stream};
    for (reach, host) in [
        (Reach::Loopback, "127.0.0.1:8080"),
        (
            Reach::Lan {
                name: NAME,
                address: None,
            },
            "192.168.1.42",
        ),
    ] {
        let mut home = Home::new(1_795_252_323_120);
        let mut random = |buffer: &mut [u8]| {
            buffer.fill(1);
            Ok(())
        };
        let reply = handle_stream(
            &mut home,
            &Request {
                method: "GET",
                path: "/wifi.html",
                host: Some(host),
                port: 8080,
                reach,
                content_type: None,
                authorization: None,
                content_length: None,
                body: b"",
            },
            1_795_252_323_120,
            &mut random,
        );
        let file: StaticFile = match reply {
            Reply::Static(file) => file,
            other => panic!("{other:?}"),
        };
        assert_eq!(file.path, "wifi.html");
        assert_eq!(file.content_type, "text/html");
        assert_eq!(cache_control(&file), "no-cache");
    }
}

// ---- api (other reaches) ----

#[test]
fn the_three_routes_are_404_in_the_home_reaches_behind_the_gate() {
    let home = Mutex::new(Home::new(1_795_252_323_120));
    home.lock()
        .unwrap()
        .set_presence(solite_core::auth::AlwaysConfirmed);
    let now = 1_795_252_323_120;
    let mut counter = 0u8;
    let mut random = |buffer: &mut [u8]| {
        counter = counter.wrapping_add(1);
        buffer.fill(counter);
        Ok(())
    };
    let mut send = |reach: Reach, host: &str, method: &str, path: &str, token: Option<&str>| {
        let header = token.map(|t| format!("Bearer {t}"));
        let reply = handle_guarded(
            &home,
            &Request {
                method,
                path,
                host: Some(host),
                port: 8080,
                reach,
                content_type: Some("application/json"),
                authorization: header.as_deref(),
                content_length: Some(2),
                body: b"{}",
            },
            now,
            &mut random,
        );
        match reply {
            Reply::Whole(response) => (response.status, response.body.unwrap_or_default()),
            other => panic!("{other:?}"),
        }
    };
    let body =
        json!({"username": "admin", "password": "correct horse battery", "displayName": "Owner"})
            .to_string();
    // The account and a token, through the home's own routes.
    let created = {
        let reply = handle_guarded(
            &home,
            &Request {
                method: "POST",
                path: "/api/v1/auth/setup",
                host: Some("127.0.0.1:8080"),
                port: 8080,
                reach: Reach::Loopback,
                content_type: Some("application/json"),
                authorization: None,
                content_length: Some(body.len() as u64),
                body: body.as_bytes(),
            },
            now,
            &mut |buffer: &mut [u8]| {
                buffer.fill(9);
                Ok(())
            },
        );
        match reply {
            Reply::Whole(response) => response,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(created.status, 201, "{:?}", created.body);
    let token = serde_json::from_str::<Value>(&created.body.unwrap()).unwrap()["accessToken"]
        .as_str()
        .unwrap()
        .to_string();
    for (reach, host) in [
        (Reach::Loopback, "127.0.0.1:8080"),
        (
            Reach::Lan {
                name: NAME,
                address: None,
            },
            "192.168.1.42",
        ),
    ] {
        for (method, path) in portal::ROUTES {
            let (status, text) = send(reach, host, method, path, Some(&token));
            assert_eq!(
                (status, text.as_str()),
                (404, r#"{"error":"Not found"}"#),
                "{method} {path}"
            );
            let (status, _) = send(reach, host, method, path, None);
            assert_eq!(status, 401, "{method} {path}: the gate first");
        }
    }
}

// ---- portal::dns ----

fn query(id: u16, name: &str, kind: u16) -> Vec<u8> {
    let mut packet = Vec::new();
    packet.extend_from_slice(&id.to_be_bytes());
    packet.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.') {
        packet.push(label.len() as u8);
        packet.extend_from_slice(label.as_bytes());
    }
    packet.push(0);
    packet.extend_from_slice(&kind.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet
}

const AP: [u8; 4] = [172, 31, 255, 1];

#[test]
fn an_a_query_is_answered_with_the_boxs_address_and_a_zero_ttl() {
    let q = query(0xBEEF, "captive.apple.com", 1);
    let reply = dns::answer(&q, AP).expect("an answer");
    assert_eq!(&reply[..2], &[0xBE, 0xEF], "the id");
    assert_eq!(reply[2] & 0x80, 0x80, "a response");
    assert_eq!(reply[3] & 0x0F, 0, "NOERROR");
    assert_eq!(
        &reply[4..12],
        &[0, 1, 0, 1, 0, 0, 0, 0],
        "one question, one answer"
    );
    assert_eq!(&reply[12..q.len()], &q[12..], "the question as asked");
    let record = &reply[q.len()..];
    assert_eq!(
        record,
        &[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 0, 0, 4, 172, 31, 255, 1]
    );
}

#[test]
fn an_aaaa_query_is_noerror_with_no_record() {
    let q = query(1, "captive.apple.com", 28);
    let reply = dns::answer(&q, AP).expect("an answer");
    assert_eq!(&reply[6..8], &[0, 0], "no answer record");
    assert_eq!(reply[3] & 0x0F, 0);
    assert_eq!(reply.len(), q.len());
}

#[test]
fn an_mx_query_is_noerror_with_no_record() {
    let q = query(1, "example.com", 15);
    let reply = dns::answer(&q, AP).expect("an answer");
    assert_eq!(&reply[6..8], &[0, 0]);
    assert_eq!(reply[3] & 0x0F, 0);
}

#[test]
fn malformed_queries_get_no_answer() {
    let good = query(1, "a.example.com", 1);
    // A response (QR set).
    let mut response = good.clone();
    response[2] |= 0x80;
    assert!(dns::answer(&response, AP).is_none());
    // Opcode 2 (status).
    let mut opcode = good.clone();
    opcode[2] |= 2 << 3;
    assert!(dns::answer(&opcode, AP).is_none());
    // Two questions.
    let mut two = good.clone();
    two[5] = 2;
    assert!(dns::answer(&two, AP).is_none());
    // A name of 256 bytes on the wire: four labels of 63.
    let label = "a".repeat(63);
    let long = query(1, &format!("{label}.{label}.{label}.{label}"), 1);
    assert!(dns::answer(&long, AP).is_none());
    // A packet of 600 bytes.
    let mut big = good.clone();
    big.resize(600, 0);
    assert!(dns::answer(&big, AP).is_none());
    // Cut in its question.
    assert!(dns::answer(&good[..good.len() - 3], AP).is_none());
    assert!(dns::answer(&good[..8], AP).is_none());
    // A compression pointer in the question.
    let mut pointer = good.clone();
    pointer[12] = 0xC0;
    assert!(dns::answer(&pointer, AP).is_none());
    // The unmodified one is answered.
    assert!(dns::answer(&good, AP).is_some());
}

// ---- portal::sim ----

/// Joins `ssid` in the simulation; the status once the attempt is over.
fn simulate(ssid: &str, password: &str) -> (Value, Option<u64>) {
    let mut portal = Portal::new(NAME, Opening::Now, 0);
    let mut wifi = SimulatedWifi::new();
    let mut now = 0;
    while now < 3_000 {
        wifi.step(&mut portal, now);
        now += 100;
    }
    assert_eq!(portal.networks().0.len(), 4, "the four synthetic networks");
    portal.request_join(settings(ssid, password), now).unwrap();
    let started = now;
    while now < started + 20_000 {
        wifi.step(&mut portal, now);
        let state = status(&portal, now);
        if state["state"] != "joining" {
            // The next turn gives the save's result.
            wifi.step(&mut portal, now + 100);
            return (status(&portal, now + 100), Some(now - started));
        }
        now += 100;
    }
    (status(&portal, now), None)
}

#[test]
fn the_simulated_home_joins_with_its_password_and_reports_an_address() {
    let (state, _) = simulate("Home-Test", "solite-test");
    assert_eq!(state["state"], "joined");
    assert_eq!(state["address"], "127.0.0.1");
    assert_eq!(state["saved"], true);
}

#[test]
fn the_simulated_home_with_a_wrong_password_fails_after_3_seconds() {
    let (state, took) = simulate("Home-Test", "not-the-password");
    assert_eq!(state["state"], "failed");
    assert_eq!(state["error"], "wrongPassword");
    assert!((3_000..3_300).contains(&took.unwrap()), "{took:?}");
}

#[test]
fn a_far_away_network_and_an_unknown_name_are_not_found() {
    assert_eq!(simulate("Far-Away", "whatever-pass").0["error"], "notFound");
    assert_eq!(
        simulate("Typed-Wrong", "whatever-pass").0["error"],
        "notFound"
    );
}

#[test]
fn the_open_cafe_joins_with_no_password() {
    assert_eq!(simulate("Cafe-Open", "").0["state"], "joined");
}
