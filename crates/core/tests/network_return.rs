//! The way back to the network: a cabled box after a general power cut (its router starts later
//! than it), and a box left on Wi-Fi by a lost cable whose stored network is gone.

mod mem_storage;

use mem_storage::MemStorage;
use solite_core::engine::{AUTH_FILE, home_installed};
use solite_core::network::{
    Cable, CableTest, EthernetStep, EthernetWatch, Link, NO_ADDRESS_MS, NetworkSetting,
    WIFI_ALONE_LINE, WIFI_ALONE_MS, WifiWatch, boot_lines_radio, cable_only, cable_test, choose,
};
use solite_core::radio::serial::ResetReason;
use solite_core::supervisor::{
    CABLE_RETRY_WAITS_MS, DAY_MS, HOUR_MS, Mode, RECORD_WORDS, Supervisor, SupervisorAdapter,
};

const SECOND: u64 = 1_000;
const MINUTE: u64 = 60 * SECOND;

// ---- After a power cut ----

#[test]
fn an_installed_box_whose_router_gives_no_address_keeps_the_ethernet_for_good() {
    // `auto`, no Wi-Fi settings, an account, a power-on: the router answers after 5 minutes.
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, false, true, true, 5 * SECOND);
    watch.link(true, 6 * SECOND);
    assert_eq!(watch.step(64 * SECOND), EthernetStep::Stay);
    // Never `OpenWifiSetup`, which stops and frees the Ethernet for the rest of the run.
    assert_eq!(watch.step(65 * SECOND), EthernetStep::NoAddressYet);
    for at in [2 * MINUTE, 5 * MINUTE, 11 * MINUTE, 48 * 60 * MINUTE] {
        assert_eq!(watch.step(at), EthernetStep::Stay, "{at}");
    }
    watch.address();
    assert_eq!(watch.step(49 * 60 * MINUTE), EthernetStep::Stay);
}

#[test]
fn an_installed_box_with_only_the_cable_starts_the_ethernet_even_with_no_link_in_5_s() {
    assert!(cable_only(NetworkSetting::Auto, true, &Ok(None)));
    // No wait for the link, whatever the lost-cable mark says.
    for lost_earlier in [false, true] {
        assert_eq!(
            cable_test(NetworkSetting::Auto, lost_earlier, true),
            CableTest::Start
        );
    }
    assert_eq!(
        choose(NetworkSetting::Auto, Cable::Only.present()),
        Link::Ethernet
    );
    assert_eq!(
        boot_lines_radio(Some(r#"{"link":"auto"}"#), Cable::Only),
        ["network: ethernet (setting auto, no Wi-Fi settings: the cable is waited for)"]
    );
}

#[test]
fn the_first_install_the_wifi_boxes_and_the_other_choices_keep_the_cable_test() {
    // (setting, installed, wifi settings)
    let stored = Ok(Some(
        r#"{"ssid":"home","password":"long enough"}"#.to_string(),
    ));
    for (setting, installed, wifi) in [
        (NetworkSetting::Auto, false, &Ok(None)),
        (NetworkSetting::Auto, false, &stored),
        (NetworkSetting::Auto, true, &stored),
        (NetworkSetting::Wifi, true, &Ok(None)),
        (NetworkSetting::Ethernet, true, &Ok(None)),
    ] {
        assert!(
            !cable_only(setting, installed, wifi),
            "{setting:?} {installed} {wifi:?}"
        );
    }
    // The first install's fallback is unchanged: the hotspot after 60 s without an address.
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, false, false, true, 5 * SECOND);
    assert_eq!(watch.step(65 * SECOND), EthernetStep::OpenWifiSetup);
    // With Wi-Fi settings, an installed box still falls back on them.
    let mut watch = EthernetWatch::new(NetworkSetting::Auto, true, true, true, 5 * SECOND);
    assert_eq!(watch.step(65 * SECOND), EthernetStep::RestartNoAddress);
}

#[test]
fn a_damaged_wifi_file_keeps_the_cable_test_and_the_hotspot_of_a_power_on() {
    // The box lived on Wi-Fi, perhaps with no cable at all: waiting for one for good would lose
    // it. Only a missing file says that the box has nothing but its cable.
    for (file, why) in [
        (Err("wifi.json: read error".to_string()), "unreadable"),
        (Ok(Some(String::new())), "empty"),
        (Ok(Some(r#"{"ssid":"ho"#.to_string())), "cut"),
        (
            Ok(Some(r#"{"ssid":"home","password":"short"}"#.to_string())),
            "refused",
        ),
    ] {
        let only = cable_only(NetworkSetting::Auto, true, &file);
        assert!(!only, "{why}");
        // The cable is tested; none: Wi-Fi, whose hotspot opens at once at a power-on.
        assert_eq!(
            cable_test(NetworkSetting::Auto, false, only),
            CableTest::Wait
        );
        // A cable that gives no address: the hotspot too.
        let mut watch = EthernetWatch::new(NetworkSetting::Auto, false, only, true, 5 * SECOND);
        assert_eq!(
            watch.step(65 * SECOND),
            EthernetStep::OpenWifiSetup,
            "{why}"
        );
    }
}

#[test]
fn the_box_is_installed_when_its_account_is_there_or_cannot_be_told() {
    let none = MemStorage::default();
    assert!(!home_installed(&&none), "no file: a blank box");
    // What a factory reset leaves.
    let reset = MemStorage::with(&[(AUTH_FILE, r#"{"version":1}"#)]);
    assert!(!home_installed(&&reset), "no account");
    let account = r#"{"version":1,"user":{"id":"11111111-1111-4111-8111-111111111111","username":"admin","displayName":"Owner","language":"en","createdAt":"2026-01-01T00:00:00.000Z"},"password":{"scheme":"pbkdf2-sha256","iterations":10000,"salt":"00000000000000000000000000000000","hash":"0000000000000000000000000000000000000000000000000000000000000000"}}"#;
    for (text, why) in [
        (account, "an account"),
        ("", "an empty file"),
        (r#"{"version":1,"user":{"#, "a cut file"),
        (r#"{"version":2}"#, "a version of tomorrow"),
        (r#"{"version":1,"password":{}}"#, "half an account"),
    ] {
        let storage = MemStorage::with(&[(AUTH_FILE, text)]);
        assert!(home_installed(&&storage), "{why}");
    }
    let unreadable = MemStorage::default();
    *unreadable.unreadable.borrow_mut() = Some(AUTH_FILE.to_string());
    assert!(home_installed(&&unreadable), "a file that cannot be read");
}

// ---- On Wi-Fi after a lost cable, the stored network gone ----

#[test]
fn ten_minutes_without_an_address_after_a_lost_cable_ask_for_one_restart() {
    let mut watch = WifiWatch::new(NetworkSetting::Auto, Some(0), 5 * SECOND);
    let due = 5 * SECOND + WIFI_ALONE_MS;
    assert_eq!(WIFI_ALONE_MS, 10 * MINUTE);
    assert_eq!(watch.next_at(), Some(due));
    assert!(!watch.step(due - 1));
    assert!(watch.step(due));
    // Asked once.
    assert!(!watch.step(due + HOUR_MS));
    assert_eq!(watch.next_at(), None);
    assert_eq!(
        WIFI_ALONE_LINE,
        "wifi: no address for 10 min since the cable was lost, restarting to try the cable again"
    );
}

#[test]
fn an_address_stops_the_count_and_its_loss_starts_it_again() {
    let mut watch = WifiWatch::new(NetworkSetting::Auto, Some(0), 0);
    watch.address();
    assert_eq!(watch.next_at(), None);
    assert!(!watch.step(5 * HOUR_MS));
    watch.lost(5 * HOUR_MS);
    // A retry that fails later does not move the count.
    watch.lost(5 * HOUR_MS + MINUTE);
    assert!(!watch.step(5 * HOUR_MS + WIFI_ALONE_MS - 1));
    assert!(watch.step(5 * HOUR_MS + WIFI_ALONE_MS));
}

#[test]
fn the_wait_of_the_last_retry_holds_the_next_one() {
    let mut watch = WifiWatch::new(NetworkSetting::Auto, Some(50 * MINUTE), 0);
    assert_eq!(watch.next_at(), Some(50 * MINUTE));
    assert!(!watch.step(50 * MINUTE - 1));
    assert!(watch.step(50 * MINUTE));
}

#[test]
fn a_box_whose_cable_was_never_lost_or_with_another_choice_is_left_alone() {
    for (setting, wait) in [
        (NetworkSetting::Auto, None),
        (NetworkSetting::Wifi, Some(0)),
        (NetworkSetting::Ethernet, Some(0)),
    ] {
        let mut watch = WifiWatch::new(setting, wait, 0);
        assert_eq!(watch.next_at(), None, "{setting:?} {wait:?}");
        assert!(!watch.step(DAY_MS), "{setting:?} {wait:?}");
    }
}

struct Rtc {
    words: [u32; RECORD_WORDS],
    restarts: usize,
}

impl SupervisorAdapter for Rtc {
    fn load(&mut self) -> [u32; RECORD_WORDS] {
        self.words
    }
    fn store(&mut self, words: &[u32; RECORD_WORDS]) {
        self.words = *words;
    }
    fn feed(&mut self) {}
    fn restart(&mut self) {
        self.restarts += 1;
    }
}

/// How the cable is found when the box tests it again.
#[derive(Clone, Copy, PartialEq)]
enum Plug {
    /// Unplugged.
    Out,
    /// Plugged into something that gives no address.
    Mute,
    /// Plugged into the new router from this time on (milliseconds of the simulation).
    BackAt(u64),
}

/// A box on `auto` with stale Wi-Fi settings, its cable lost at the start, run second by second for
/// `total` as `main.rs` and `serving.rs` wire it: the restarts, the times (minutes) of the cable
/// retries, and the minute it got an address.
fn run(plug: Plug, total: u64) -> (usize, Vec<u64>, Option<u64>) {
    let mut rtc = Rtc {
        words: [0; RECORD_WORDS],
        restarts: 0,
    };
    let mut now = 0;
    let mut retries = Vec::new();
    let mut sup = Supervisor::boot(&mut rtc, ResetReason::PowerOn);
    let mut first = true;
    while now < total {
        let boot = now;
        let plugged = match plug {
            Plug::Out => false,
            Plug::Mute => true,
            Plug::BackAt(at) => now >= at,
        };
        // The first boot runs on the cable, lost at once.
        let test = cable_test(NetworkSetting::Auto, sup.cable_lost_earlier(), false);
        let wired = first || (test == CableTest::Wait && plugged);
        let mut ethernet = EthernetWatch::new(NetworkSetting::Auto, true, true, first, 0);
        let mut wifi = WifiWatch::new(NetworkSetting::Auto, sup.cable_retry_wait(), 0);
        if first {
            ethernet.link(false, 0);
        } else if wired {
            ethernet.link(true, 0);
        }
        first = false;
        loop {
            now += SECOND;
            let ms = now - boot;
            assert!(!sup.tick(&mut rtc, ms, &mut |_| {}));
            if now >= total {
                break;
            }
            if wired {
                if matches!(plug, Plug::BackAt(at) if boot >= at) {
                    return (rtc.restarts, retries, Some(now / MINUTE));
                }
                if ethernet.step(ms) != EthernetStep::Stay {
                    sup.incident(
                        &mut rtc,
                        solite_core::supervisor::Reason::CableLost,
                        "test",
                        &mut |_| {},
                    );
                    break;
                }
            } else if wifi.step(ms) {
                retries.push(now / MINUTE);
                sup.cable_retry(&mut rtc, "test", &mut |_| {});
                break;
            }
        }
        if now < total {
            sup = Supervisor::boot(&mut rtc, ResetReason::Software);
            assert_eq!(sup.mode(), Mode::Normal);
            assert_eq!(sup.status().restarts_last_day, 0, "never counted");
            assert_eq!(sup.status().last_incident, None);
        }
    }
    (rtc.restarts, retries, None)
}

#[test]
fn a_router_changed_brings_the_box_back_on_its_cable() {
    // The new router is plugged in 5 minutes after the old one went.
    let (restarts, retries, back) = run(Plug::BackAt(5 * MINUTE), DAY_MS);
    assert_eq!((restarts, retries), (2, vec![11]));
    assert_eq!(back, Some(11));
    // Later than the first retry: the cable is tried again an hour after, without a mark.
    let (restarts, retries, back) = run(Plug::BackAt(30 * MINUTE), DAY_MS);
    assert_eq!((restarts, retries), (3, vec![11, 71]));
    assert_eq!(back, Some(71));
}

#[test]
fn in_24_hours_without_any_network_the_box_restarts_17_times_at_worst() {
    assert_eq!(
        CABLE_RETRY_WAITS_MS,
        [HOUR_MS, 2 * HOUR_MS, 4 * HOUR_MS],
        "at most once an hour, then less often"
    );
    // No cable: the lost cable's restart, then 8 retries.
    let (restarts, retries, _) = run(Plug::Out, DAY_MS);
    assert_eq!(retries, [11, 71, 191, 431, 671, 911, 1151, 1391]);
    assert_eq!(restarts, 1 + 8);
    // A cable that gives no address: each retry costs a second restart, 60 s later.
    let (restarts, retries, _) = run(Plug::Mute, DAY_MS);
    assert_eq!(retries.len(), 8);
    assert_eq!(restarts, 1 + 2 * 8);
    let apart = retries.windows(2).map(|w| w[1] - w[0]).min();
    assert!(apart >= Some(60), "{retries:?}");
    assert_eq!(NO_ADDRESS_MS, MINUTE);
}
