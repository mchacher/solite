//! The Mac host's simulated Wi-Fi (spec 101, R7): four synthetic networks and their rules, one more
//! driver of the same `Portal` the firmware drives. Nothing here touches a radio or a disk.

use std::net::Ipv4Addr;

use super::{Action, Event, Portal, ScanRecord};
use crate::network::WifiSettings;

/// How long a simulated scan lasts.
const SCAN_MS: u64 = 1_000;
/// How long a join that succeeds takes.
const JOIN_MS: u64 = 1_000;
/// A join that fails: its two disconnections, at these delays, the second ending the attempt.
const FAIL_FIRST_MS: u64 = 1_500;
const FAIL_SECOND_MS: u64 = 3_000;

/// The synthetic networks: name, signal in dBm, secured.
const NETWORKS: [(&str, i8, bool); 4] = [
    ("Home-Test", -50, true),
    ("Neighbour", -72, true),
    ("Cafe-Open", -80, false),
    ("Far-Away", -88, true),
];

/// The password of `Home-Test`.
const HOME_PASSWORD: &str = "solite-test";

/// ESP-IDF's reasons for a wrong password (auth fail) and a network not found.
const AUTH_FAIL: u16 = 202;
const NO_AP_FOUND: u16 = 201;

enum Outcome {
    Joined,
    WrongPassword,
    NotFound,
}

fn outcome(settings: &WifiSettings) -> Outcome {
    match NETWORKS
        .iter()
        .find(|(ssid, _, _)| *ssid == settings.ssid())
    {
        None => Outcome::NotFound,
        Some(("Far-Away", _, _)) => Outcome::NotFound,
        Some((_, _, false)) => Outcome::Joined,
        Some(("Home-Test", _, _)) if settings.password() == HOME_PASSWORD => Outcome::Joined,
        Some(_) => Outcome::WrongPassword,
    }
}

struct Joining {
    started: u64,
    outcome: Outcome,
    /// The disconnections already sent (a failing join sends two).
    sent: u8,
}

/// The simulated radio: it does what the portal's actions say, after the delays above.
#[derive(Default)]
pub struct SimulatedWifi {
    scan_done_at: Option<u64>,
    joining: Option<Joining>,
}

impl SimulatedWifi {
    pub fn new() -> SimulatedWifi {
        SimulatedWifi::default()
    }

    /// One turn: the portal's clock, its actions done, the results of what is due given back.
    pub fn step(&mut self, portal: &mut Portal, now: u64) {
        portal.tick(now);
        for action in portal.take_actions() {
            match action {
                Action::Scan => self.scan_done_at = Some(now + SCAN_MS),
                Action::Join(settings) => {
                    self.joining = Some(Joining {
                        started: now,
                        outcome: outcome(&settings),
                        sent: 0,
                    });
                }
                // The Mac has no Wi-Fi file: the save "succeeds".
                Action::Save(_) => portal.on_event(Event::SaveResult(true), now),
                Action::CloseAp(_) => {
                    self.scan_done_at = None;
                    self.joining = None;
                }
                Action::OpenAp | Action::PauseStored | Action::ResumeStored | Action::StartSntp => {
                }
            }
        }
        if self.scan_done_at.is_some_and(|at| now >= at) {
            self.scan_done_at = None;
            let records = NETWORKS
                .iter()
                .map(|(ssid, rssi, secure)| ScanRecord {
                    ssid: ssid.as_bytes().to_vec(),
                    rssi: *rssi,
                    secure: *secure,
                })
                .collect();
            portal.on_event(Event::ScanDone(records), now);
        }
        if let Some(joining) = &mut self.joining {
            let elapsed = now.saturating_sub(joining.started);
            match joining.outcome {
                Outcome::Joined if elapsed >= JOIN_MS => {
                    self.joining = None;
                    portal.on_event(Event::Associated, now);
                    // The Mac has a loopback address to report.
                    portal.on_event(Event::Joined(Ipv4Addr::LOCALHOST), now);
                }
                Outcome::WrongPassword | Outcome::NotFound => {
                    let code = if matches!(joining.outcome, Outcome::WrongPassword) {
                        AUTH_FAIL
                    } else {
                        NO_AP_FOUND
                    };
                    let due = match joining.sent {
                        0 => elapsed >= FAIL_FIRST_MS,
                        _ => elapsed >= FAIL_SECOND_MS,
                    };
                    if due {
                        joining.sent += 1;
                        if joining.sent == 2 {
                            self.joining = None;
                        }
                        portal.on_event(Event::Disconnected(code), now);
                    }
                }
                Outcome::Joined => {}
            }
        }
    }
}
