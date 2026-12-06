//! The box's setup hotspot (spec 101, D127): when it opens and closes, the join of the network a
//! phone chose, the list of networks, and the rules of the requests that come in through it. The
//! core never touches the radio: the firmware (and the Mac host's simulation) feeds the portal the
//! driver's events and the time, and does what its actions say, as `network::Backoff` and the
//! lines are used by `wifi.rs`.
//!
//! The portal is a state machine with inputs (events, the monotonic time in milliseconds) and
//! outputs (actions, log lines). Nothing here names the home's network or a password in a line or
//! in `Debug`: the chosen settings are `WifiSettings`, which hides both.

pub mod dns;
pub mod routes;
pub mod sim;

use std::net::{IpAddr, Ipv4Addr};

use serde::Serialize;

use crate::network::{JoinError, Link, WifiSettings, ap_ssid, join_error};

pub use routes::ROUTES;

/// The setup window: the 10 minutes after a power-on, the first account's presence window.
pub const SETUP_WINDOW_MS: u64 = crate::auth::BOOT_CONFIRM_MS;
/// With valid settings, the hotspot opens when the stored network is not joined after this long.
pub const FALLBACK_MS: u64 = 120_000;
/// A join ends in failure this long after it began.
pub const JOIN_TIMEOUT_MS: u64 = 30_000;
/// Once joined, the hotspot stays up this long so that the phone reads the address.
pub const LINGER_MS: u64 = 120_000;
/// The shortest time between two scans.
pub const SCAN_MIN_INTERVAL_MS: u64 = 10_000;
/// A scan that gave no result after this long is taken as over (the page's button is freed).
pub const SCAN_TIMEOUT_MS: u64 = 15_000;
/// The networks the list holds: bound of the list.
pub const MAX_NETWORKS: usize = 20;
/// The scan records read from the driver: bound of one scan's input.
pub const MAX_SCAN_RECORDS: usize = 40;
/// The longest SSID, in bytes (802.11).
const MAX_SSID_BYTES: usize = 32;
/// The hotspot's address, `172.31.255.1/24`.
pub const AP_ADDRESS: [u8; 4] = [172, 31, 255, 1];
/// A request body over this many bytes is refused (413).
pub const MAX_BODY_BYTES: usize = 1024;
/// The log lines waiting to be taken: bound of the queue (the oldest is dropped).
const MAX_LINES: usize = 16;

/// True for a request that came in through the hotspot: its peer is in `172.31.255.0/24`, or it
/// was addressed to `172.31.255.1` (lwIP accepts a packet for any address of the box on any
/// interface, so a phone with a hand-set route could reach the box's home address: the peer rule
/// keeps it in the setup reach). Either is enough. An IPv4-mapped IPv6 address is read as the IPv4
/// one; any other IPv6 address is the setup reach, as is an address the caller cannot read (fail
/// closed).
pub fn reach_of(local: IpAddr, peer: IpAddr) -> bool {
    // The radio image's server is dual-stack: lwIP gives an IPv4 client as `::ffff:a.b.c.d`.
    match (local.to_canonical(), peer.to_canonical()) {
        (IpAddr::V4(local), IpAddr::V4(peer)) => {
            in_hotspot_block(peer) || local.octets() == AP_ADDRESS
        }
        // A genuine IPv6 address: the box serves IPv4 only, nothing of the home goes to it.
        _ => true,
    }
}

fn in_hotspot_block(address: Ipv4Addr) -> bool {
    address.octets()[..3] == AP_ADDRESS[..3]
}

/// Why the hotspot is never opened at this boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeverReason {
    /// The network choice is Ethernet.
    Ethernet,
    /// A boot that is not a power-on (a software restart, a crash, a watchdog, a brown-out).
    NotPowerOn,
}

/// When the hotspot opens at this boot, decided once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// At once: a power-on with no usable settings.
    Now,
    /// A power-on with valid settings: when they are not joined within `FALLBACK_MS`.
    AfterFallback,
    Never(NeverReason),
}

/// The decision of R1: the link, whether `/data/wifi.json` holds usable settings, whether the
/// boot is a power-on. The engine's mode is not an input: the safe mode keeps the hotspot.
pub fn opening(link: Link, settings_usable: bool, power_on: bool) -> Opening {
    if link != Link::Wifi {
        return Opening::Never(NeverReason::Ethernet);
    }
    if !power_on {
        return Opening::Never(NeverReason::NotPowerOn);
    }
    if settings_usable {
        Opening::AfterFallback
    } else {
        Opening::Now
    }
}

/// The line at boot when no hotspot opens although the box has no usable settings.
pub fn never_line(reason: NeverReason, settings_usable: bool) -> Option<String> {
    match reason {
        NeverReason::NotPowerOn if !settings_usable => Some(
            "wifi-setup: no hotspot (not a power-on: unplug the box and plug it back in)".into(),
        ),
        _ => None,
    }
}

/// The line when the captive DNS cannot start.
pub fn no_dns_line(error: &str) -> String {
    format!(
        "wifi-setup: no captive DNS ({error}), the page is at http://{}/",
        Ipv4Addr::from(AP_ADDRESS)
    )
}

/// Why the hotspot closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    /// A network was joined (and its linger is over).
    Joined,
    /// The stored network was joined.
    StoredJoined,
    /// The window is over.
    Time,
}

impl CloseReason {
    pub fn as_str(self) -> &'static str {
        match self {
            CloseReason::Joined => "joined",
            CloseReason::StoredJoined => "stored network joined",
            CloseReason::Time => "time",
        }
    }
}

/// What the firmware does, one of each kind pending at most (a newer one replaces only its kind;
/// `Save` is never dropped before it is taken).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Switch the radio to station plus access point, with the hotspot's address and DHCP.
    OpenAp,
    /// Pause the stored network's retries (a phone is joined, or a join runs).
    PauseStored,
    ResumeStored,
    /// Join this network.
    Join(WifiSettings),
    /// Scan the 2.4 GHz channels and give back `Event::ScanDone`.
    Scan,
    /// Write these settings to `/data/wifi.json` and give back `Event::SaveResult`.
    Save(WifiSettings),
    /// Start the clock (SNTP): the box has an address.
    StartSntp,
    /// Back to station only: the hotspot, its DHCP and its DNS are freed.
    CloseAp(CloseReason),
}

/// What the driver tells the portal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    ScanDone(Vec<ScanRecord>),
    /// A phone joined the hotspot / left it.
    PhoneJoined,
    PhoneLeft,
    /// The station associated with the chosen network (no address yet).
    Associated,
    /// The station got an address from the chosen network.
    Joined(Ipv4Addr),
    /// The station was disconnected from the chosen network, with ESP-IDF's reason. The box's own
    /// leave (reason 8) is not reported.
    Disconnected(u16),
    /// The stored network gave an address.
    StoredJoined,
    /// The write of the settings: `true` when it succeeded.
    SaveResult(bool),
}

/// One access point as the driver gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanRecord {
    pub ssid: Vec<u8>,
    pub rssi: i8,
    pub secure: bool,
}

/// One network of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Network {
    pub ssid: String,
    /// 0 to 4 bars.
    pub signal: u8,
    pub secure: bool,
}

/// 4 at -55 dBm or more, 3 to -65, 2 to -75, 1 to -85, else 0.
fn signal_bucket(rssi: i8) -> u8 {
    match rssi {
        -55..=i8::MAX => 4,
        -65..=-56 => 3,
        -75..=-66 => 2,
        -85..=-76 => 1,
        _ => 0,
    }
}

/// The list the page shows: hidden and non-UTF-8 names dropped, one entry per name (the
/// strongest), the `MAX_NETWORKS` strongest, sorted by bars then name.
fn normalise(records: Vec<ScanRecord>) -> Vec<Network> {
    let mut found: Vec<(String, i8, bool)> = records
        .into_iter()
        .take(MAX_SCAN_RECORDS)
        .filter_map(|record| {
            let ssid = String::from_utf8(record.ssid).ok()?;
            (!ssid.is_empty() && ssid.len() <= MAX_SSID_BYTES).then_some((
                ssid,
                record.rssi,
                record.secure,
            ))
        })
        .collect();
    // The program's one sort (spec 106): its index vectors are in the heap, so nothing large goes
    // on the box's 8 KB main task, where this runs under fat LTO (spec 095's review counted 8.4 KB
    // there with `std`'s stable sort and its 4 KB stack buffer, 25 networks in view).
    // One per name, the strongest: the sort puts it first among the same name.
    crate::sort::sort_by(&mut found, |a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    found.dedup_by(|later, first| later.0 == first.0);
    crate::sort::sort_by(&mut found, |a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    found.truncate(MAX_NETWORKS);
    let mut list: Vec<Network> = found
        .into_iter()
        .map(|(ssid, rssi, secure)| Network {
            ssid,
            signal: signal_bucket(rssi),
            secure,
        })
        .collect();
    crate::sort::sort_by(&mut list, |a, b| {
        b.signal.cmp(&a.signal).then(a.ssid.cmp(&b.ssid))
    });
    list
}

/// Why a join is not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinRefusal {
    InProgress,
    AlreadyJoined,
    /// No hotspot is open.
    NotOpen,
}

/// What `GET /api/v1/system/wifi` answers (R3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: &'static str,
    pub error: Option<&'static str>,
    pub name: String,
    pub address: Option<String>,
    pub saved: bool,
    pub closes_in: u64,
    pub window_left: u64,
}

struct Attempt {
    started: u64,
    disconnections: u8,
    associated: bool,
    last: Option<JoinError>,
    settings: WifiSettings,
}

enum Phase {
    /// The fallback's wait: the stored network is being tried, nothing is open.
    Waiting,
    Open,
    Joining(Attempt),
    /// Joined; the hotspot closes at `until`.
    Joined {
        until: u64,
    },
    Closed,
}

#[derive(Default)]
struct Pending {
    open: bool,
    close: Option<CloseReason>,
    scan: bool,
    pause: bool,
    resume: bool,
    join: Option<WifiSettings>,
    save: Option<WifiSettings>,
    start_clock: bool,
}

/// The hotspot's state, shared (behind a `Mutex`, never the home's) by the radio's loop and the
/// HTTP server.
pub struct Portal {
    /// The box's host name (`solite-ab12cd`).
    name: String,
    /// The hotspot's name (`Solite-ab12cd`).
    ssid: String,
    /// The box's own address as a page address (`172.31.255.1`; the Mac demo's listen address):
    /// the 302 always goes there, never to what a request's `Host` says.
    page_address: String,
    has_stored: bool,
    window_end: u64,
    fallback_at: u64,
    phase: Phase,
    show_failed: bool,
    error: Option<JoinError>,
    address: Option<Ipv4Addr>,
    saved: bool,
    phone: bool,
    /// At most `MAX_NETWORKS`.
    networks: Vec<Network>,
    scanning: bool,
    last_scan: Option<u64>,
    pending: Pending,
    /// At most `MAX_LINES`.
    lines: Vec<String>,
}

impl std::fmt::Debug for Portal {
    // Neither the chosen network, nor a password, nor the names the scan heard.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let phase = match self.phase {
            Phase::Waiting => "waiting",
            Phase::Open => "open",
            Phase::Joining(_) => "joining",
            Phase::Joined { .. } => "joined",
            Phase::Closed => "closed",
        };
        f.debug_struct("Portal")
            .field("phase", &phase)
            .field("networks", &self.networks.len())
            .finish()
    }
}

impl Portal {
    /// A portal for this boot. `now` is the monotonic time of the station's start: the window and
    /// the fallback count from it.
    pub fn new(host_name: &str, opening: Opening, now: u64) -> Portal {
        let mut portal = Portal {
            name: host_name.to_string(),
            ssid: ap_ssid(host_name),
            page_address: Ipv4Addr::from(AP_ADDRESS).to_string(),
            has_stored: opening == Opening::AfterFallback,
            window_end: now.saturating_add(SETUP_WINDOW_MS),
            fallback_at: now.saturating_add(FALLBACK_MS),
            phase: Phase::Closed,
            show_failed: false,
            error: None,
            address: None,
            saved: false,
            phone: false,
            networks: Vec::new(),
            scanning: false,
            last_scan: None,
            pending: Pending::default(),
            lines: Vec::new(),
        };
        match opening {
            Opening::Now => portal.open_ap(now),
            Opening::AfterFallback => portal.phase = Phase::Waiting,
            Opening::Never(_) => {}
        }
        portal
    }

    /// The box's host name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Sets the address the 302 points to (the Mac host passes its listen address).
    pub fn set_address(&mut self, address: String) {
        self.page_address = address;
    }

    /// The address the 302 points to.
    pub fn page_address(&self) -> &str {
        &self.page_address
    }

    /// The hotspot's name.
    pub fn ssid(&self) -> &str {
        &self.ssid
    }

    /// True while the hotspot is up (the radio's loop wakes often then).
    pub fn is_open(&self) -> bool {
        matches!(
            self.phase,
            Phase::Open | Phase::Joining(_) | Phase::Joined { .. }
        )
    }

    /// True while a join of the network a phone chose is running.
    pub fn is_joining(&self) -> bool {
        matches!(self.phase, Phase::Joining(_))
    }

    /// True until the portal has closed or can never open: the radio's loop keeps feeding it.
    pub fn is_live(&self) -> bool {
        !matches!(self.phase, Phase::Closed)
    }

    fn push_line(&mut self, line: String) {
        if self.lines.len() == MAX_LINES {
            self.lines.remove(0);
        }
        self.lines.push(line);
    }

    fn open_ap(&mut self, now: u64) {
        self.phase = Phase::Open;
        self.pending.open = true;
        self.pending.scan = true;
        self.scanning = true;
        self.last_scan = Some(now);
        let left = self.window_end.saturating_sub(now).div_ceil(1000);
        self.push_line(format!(
            "wifi-setup: hotspot {} open, closes in {left} s",
            self.ssid
        ));
    }

    fn close(&mut self, reason: CloseReason) {
        if matches!(self.phase, Phase::Closed) {
            return;
        }
        self.phase = Phase::Closed;
        self.pending.close = Some(reason);
        self.pending.scan = false;
        self.pending.join = None;
        self.scanning = false;
        self.phone = false;
        self.push_line(format!("wifi-setup: hotspot closed ({})", reason.as_str()));
    }

    fn fail(&mut self, error: JoinError, now: u64) {
        self.phase = Phase::Open;
        self.show_failed = true;
        self.error = Some(error);
        self.pending.join = None;
        if self.has_stored && !self.phone {
            self.pending.resume = true;
            self.pending.pause = false;
        }
        if now >= self.window_end {
            self.close(CloseReason::Time);
        }
    }

    fn succeed(&mut self, settings: WifiSettings, address: Ipv4Addr, now: u64) {
        self.address = Some(address);
        self.error = None;
        self.show_failed = false;
        self.saved = false;
        self.pending.save = Some(settings);
        self.pending.start_clock = true;
        self.phase = Phase::Joined {
            until: now.saturating_add(LINGER_MS),
        };
        // The home's network is in the hotspot's block: the two clash, no linger.
        if in_hotspot_block(address) {
            self.close(CloseReason::Joined);
        }
    }

    /// What the driver reports.
    pub fn on_event(&mut self, event: Event, now: u64) {
        match event {
            Event::ScanDone(records) => {
                self.scanning = false;
                if !matches!(self.phase, Phase::Closed) {
                    self.networks = normalise(records);
                }
            }
            Event::PhoneJoined => {
                self.phone = true;
                self.push_line("wifi-setup: a phone joined".into());
                if matches!(self.phase, Phase::Open) && self.has_stored {
                    self.pending.pause = true;
                    self.pending.resume = false;
                }
            }
            Event::PhoneLeft => {
                self.phone = false;
                self.push_line("wifi-setup: the phone left".into());
                if matches!(self.phase, Phase::Open) && self.has_stored {
                    self.pending.resume = true;
                    self.pending.pause = false;
                }
            }
            Event::Associated => {
                if let Phase::Joining(attempt) = &mut self.phase {
                    attempt.associated = true;
                }
            }
            Event::Disconnected(code) => {
                let mut failed = None;
                if let Phase::Joining(attempt) = &mut self.phase {
                    attempt.associated = false;
                    attempt.disconnections = attempt.disconnections.saturating_add(1);
                    attempt.last = Some(join_error(code));
                    if attempt.disconnections >= 2 {
                        failed = attempt.last;
                    }
                }
                if let Some(error) = failed {
                    self.fail(error, now);
                }
            }
            Event::Joined(address) => {
                let settings = match &self.phase {
                    Phase::Joining(attempt) => Some(attempt.settings.clone()),
                    _ => None,
                };
                if let Some(settings) = settings {
                    self.succeed(settings, address, now);
                }
            }
            Event::StoredJoined => match self.phase {
                Phase::Waiting => self.phase = Phase::Closed,
                Phase::Open if self.has_stored => self.close(CloseReason::StoredJoined),
                _ => {}
            },
            Event::SaveResult(saved) => {
                self.saved = saved;
                self.push_line(if saved {
                    "wifi-setup: settings saved".into()
                } else {
                    "wifi-setup: settings not saved".into()
                });
            }
        }
    }

    /// The time passes: the fallback opens, the window and the lingers end, a join times out.
    pub fn tick(&mut self, now: u64) {
        match &self.phase {
            Phase::Waiting if now >= self.window_end => self.phase = Phase::Closed,
            Phase::Waiting if now >= self.fallback_at => self.open_ap(now),
            Phase::Open if now >= self.window_end => self.close(CloseReason::Time),
            Phase::Joining(attempt) if now.saturating_sub(attempt.started) >= JOIN_TIMEOUT_MS => {
                let error = if attempt.associated {
                    JoinError::NoAddress
                } else {
                    attempt.last.unwrap_or(JoinError::Failed)
                };
                self.fail(error, now);
            }
            Phase::Joined { until } if now >= *until => self.close(CloseReason::Joined),
            _ => {}
        }
        if self.scanning
            && self
                .last_scan
                .is_some_and(|at| now.saturating_sub(at) >= SCAN_TIMEOUT_MS)
        {
            self.scanning = false;
        }
    }

    /// The actions to do now, in an order that is safe: open, the stored network's pause and
    /// resume, the join, the scan, the save, the clock, and the close last.
    pub fn take_actions(&mut self) -> Vec<Action> {
        let pending = std::mem::take(&mut self.pending);
        let mut actions = Vec::new();
        if pending.open {
            actions.push(Action::OpenAp);
        }
        if pending.pause {
            actions.push(Action::PauseStored);
        }
        if pending.resume {
            actions.push(Action::ResumeStored);
        }
        if let Some(settings) = pending.join {
            actions.push(Action::Join(settings));
        }
        if pending.scan {
            actions.push(Action::Scan);
        }
        if let Some(settings) = pending.save {
            actions.push(Action::Save(settings));
        }
        if pending.start_clock {
            actions.push(Action::StartSntp);
        }
        if let Some(reason) = pending.close {
            actions.push(Action::CloseAp(reason));
        }
        actions
    }

    /// The log lines waiting, oldest first.
    pub fn take_lines(&mut self) -> Vec<String> {
        std::mem::take(&mut self.lines)
    }

    /// A join of the network a phone chose.
    pub fn request_join(&mut self, settings: WifiSettings, now: u64) -> Result<(), JoinRefusal> {
        match self.phase {
            Phase::Joining(_) => return Err(JoinRefusal::InProgress),
            Phase::Joined { .. } => return Err(JoinRefusal::AlreadyJoined),
            Phase::Waiting | Phase::Closed => return Err(JoinRefusal::NotOpen),
            Phase::Open if now >= self.window_end => return Err(JoinRefusal::NotOpen),
            Phase::Open => {}
        }
        self.error = None;
        self.show_failed = false;
        self.saved = false;
        self.address = None;
        self.pending.join = Some(settings.clone());
        if self.has_stored {
            self.pending.pause = true;
            self.pending.resume = false;
        }
        self.phase = Phase::Joining(Attempt {
            started: now,
            disconnections: 0,
            associated: false,
            last: None,
            settings,
        });
        Ok(())
    }

    /// A new scan, at most one per `SCAN_MIN_INTERVAL_MS`; refused while a join runs. The list is
    /// kept until the scan is done.
    pub fn request_scan(&mut self, now: u64) {
        if !matches!(self.phase, Phase::Open) {
            return;
        }
        if self.scanning
            || self
                .last_scan
                .is_some_and(|at| now.saturating_sub(at) < SCAN_MIN_INTERVAL_MS)
        {
            return;
        }
        self.pending.scan = true;
        self.scanning = true;
        self.last_scan = Some(now);
        self.show_failed = false;
    }

    /// The networks heard, and whether a scan runs.
    pub fn networks(&self) -> (&[Network], bool) {
        (&self.networks, self.scanning)
    }

    /// The status of R3.4, or `None` when no hotspot is open.
    pub fn status(&self, now: u64) -> Option<Status> {
        let (state, closes_at) = match &self.phase {
            Phase::Waiting | Phase::Closed => return None,
            Phase::Open if self.show_failed => ("failed", self.window_end),
            Phase::Open => ("open", self.window_end),
            // A join is let finish after the window: the page must not read a closed hotspot.
            Phase::Joining(attempt) => (
                "joining",
                self.window_end
                    .max(attempt.started.saturating_add(JOIN_TIMEOUT_MS)),
            ),
            Phase::Joined { until } => ("joined", *until),
        };
        Some(Status {
            state,
            error: self.error.map(JoinError::as_str),
            name: self.name.clone(),
            address: self.address.map(|a| a.to_string()),
            saved: self.saved,
            closes_in: closes_at.saturating_sub(now).div_ceil(1000),
            window_left: self.window_end.saturating_sub(now).div_ceil(1000),
        })
    }
}
