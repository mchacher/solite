//! The radio image's Wi-Fi link (feature `radio`, spec 023 R1 to R3): the station built from
//! `/data/wifi.json` with no copy in NVS, its retries, the clock set by SNTP, and the loop of
//! `main` that starts the server once the engine has loaded the home. The rules (settings, waits,
//! reasons, lines) are the core's (`solite_core::network`, spec 022); this file gives them
//! ESP-IDF. The setup hotspot (spec 101) is the core's `Portal`: this loop feeds it the driver's
//! events and the time, and does what its actions say (the access point, the scan, the join, the
//! write of `wifi.json`, the DNS thread).

use std::ffi::CString;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::{EspSubscription, EspSystemEventLoop, System};
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::ipv4;
use esp_idf_svc::netif::{EspNetif, IpEvent, NetifConfiguration};
use esp_idf_svc::sntp::{EspSntp, SntpConf};
use esp_idf_svc::sys::{
    esp_log_level_set, esp_log_level_t_ESP_LOG_WARN, esp_netif_set_hostname,
    esp_sntp_servermode_dhcp, esp_wifi_clear_ap_list, esp_wifi_scan_get_ap_records,
    esp_wifi_set_ps, esp_wifi_set_storage, wifi_ap_record_t, wifi_auth_mode_t_WIFI_AUTH_OPEN,
    wifi_ps_type_t_WIFI_PS_NONE, wifi_storage_t_WIFI_STORAGE_RAM,
};
use esp_idf_svc::wifi::config::ScanConfig;
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, ClientConfiguration, Configuration, EspWifi,
    WifiDeviceId, WifiDriver, WifiEvent,
};
use solite_core::devices::lock;
use solite_core::home::Home;
use solite_core::network::{
    Backoff, WifiSettings, ap_ssid, connected_line, retry_line, wifi_reason,
};
use solite_core::portal::{
    self, Action, CloseReason, Event as PortalEvent, MAX_SCAN_RECORDS, Opening, Portal, ScanRecord,
};

use crate::captive_dns;
use crate::console::WIFI_FILE;
use crate::http_server::{self, Server};
use crate::mdns;
use crate::memory;
use crate::radio_engine::Shared;

/// Set once the station has started: the ESP32's random generator is then fed by its radio, and
/// the entropy switch of spec 021 must not run (R3.4).
pub static WIFI_STARTED: AtomicBool = AtomicBool::new(false);
/// The saver's gate (R3.2): set by the first SNTP sync or `CLOCK_WAIT_MS` after the station's
/// start, whichever comes first; set at once without Wi-Fi.
pub static CLOCK_SET: AtomicBool = AtomicBool::new(false);
/// Set by the first SNTP sync: its line is logged once, by `run`'s loop.
static CLOCK_SYNCED: AtomicBool = AtomicBool::new(false);
/// The time of the first SNTP sync, in s since the epoch (0 until then; 32 bits, the ESP32 has no
/// 64-bit atomics; enough until 2106): the callback runs on
/// lwIP's task, whose stack is small, so it only stores it and `run` formats the line.
static CLOCK_SYNCED_SECS: AtomicU32 = AtomicU32::new(0);
/// How often `run`'s loop looks for the first sync's line while the clock is not synced, in ms.
const SYNC_LINE_POLL_MS: u64 = 1_000;

/// The engine's saves wait at most this long for the clock, from the station's start, in ms.
pub const CLOCK_WAIT_MS: u64 = 20_000;
/// The `memory-network:` snapshot is logged this long after the first `serving:` line, in ms.
const SNAPSHOT_AFTER_MS: u64 = 10_000;
/// The server's port.
pub const HTTP_PORT: u16 = 80;
/// While the setup hotspot is live, the loop looks at it this often, in ms.
const PORTAL_TICK_MS: u64 = 250;
/// The hotspot's interface is waited for this long before its DNS socket is made, in ms.
const AP_ADDRESS_WAIT_MS: u64 = 3_000;

/// What wakes `main`'s loop: the Wi-Fi driver's events, and the engine's home.
pub enum Event {
    Started,
    /// The station associated with its network (no address yet).
    Associated,
    Disconnected(u16),
    GotIp(Ipv4Addr),
    /// A phone joined the setup hotspot, or left it.
    PhoneJoined,
    PhoneLeft,
    /// The engine has loaded the home: the server can start.
    Home(Shared),
    /// The engine stopped before it had a home.
    NoHome(String),
}

/// The DHCP host name, `solite-<6 hex>`: the last three bytes of the station's MAC address.
fn host_name(mac: [u8; 6]) -> String {
    format!("solite-{:02x}{:02x}{:02x}", mac[3], mac[4], mac[5])
}

/// The settings live in RAM only: ESP-IDF never writes the SSID or the password to NVS (D33).
#[allow(unsafe_code)]
fn keep_in_ram() -> Result<(), String> {
    // SAFETY: takes an enum value; valid once the Wi-Fi driver is initialised (EspWifi::new did).
    let code = unsafe { esp_wifi_set_storage(wifi_storage_t_WIFI_STORAGE_RAM) };
    check(code, "wifi: cannot keep the settings in RAM")
}

/// ESP-IDF's own `wifi` tag at warnings only: its information lines name the SSID (R1.6).
#[allow(unsafe_code)]
fn quiet_driver_log() {
    // SAFETY: the tag is a static NUL-terminated string; the call only records a level for it.
    unsafe { esp_log_level_set(c"wifi".as_ptr(), esp_log_level_t_ESP_LOG_WARN) };
}

/// The time server the DHCP server gives (option 42) is taken when it gives one (R3.1).
#[allow(unsafe_code)]
fn ntp_from_dhcp() {
    // SAFETY: takes a flag; called before the DHCP client starts, as ESP-IDF asks.
    unsafe { esp_sntp_servermode_dhcp(true) };
}

/// Power save off (R1.5): the box is on USB or mains, and the modem sleep delays every packet.
#[allow(unsafe_code)]
fn power_save_off() -> Result<(), String> {
    // SAFETY: takes an enum value; valid once the Wi-Fi driver is initialised.
    let code = unsafe { esp_wifi_set_ps(wifi_ps_type_t_WIFI_PS_NONE) };
    check(code, "wifi: cannot switch power save off")
}

/// Gives the station's network interface its DHCP host name, before DHCP starts.
#[allow(unsafe_code)]
fn set_host_name(wifi: &EspWifi<'static>, name: &str) -> Result<(), String> {
    let name = CString::new(name).map_err(|e| e.to_string())?;
    // SAFETY: the interface handle is the live station interface owned by `wifi`; ESP-IDF copies
    // the NUL-terminated name, which outlives the call.
    let code = unsafe { esp_netif_set_hostname(wifi.sta_netif().handle(), name.as_ptr()) };
    check(code, "wifi: cannot set the host name")
}

fn check(code: i32, what: &str) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("{what} (error {code})"))
    }
}

/// The station, its event subscriptions and its clock service, kept for the whole run.
pub struct Station {
    wifi: EspWifi<'static>,
    name: &'static str,
    /// The setup hotspot's state, shared with the HTTP server (never behind the home's lock).
    portal: Arc<Mutex<Portal>>,
    /// The portal's clock starts here: the station's start.
    origin: Instant,
    /// The network the station is set to and retries: the stored one, then the one a phone chose
    /// once it was joined. `None` for a box with no settings.
    client: Option<ClientConfiguration>,
    /// The network a phone chose, while its join runs or until the hotspot closes.
    chosen: Option<ClientConfiguration>,
    /// The hotspot's name and its DNS thread's stop flag, while it is open.
    access_point: Option<AccessPoint>,
    _wifi_events: EspSubscription<'static, System>,
    _ip_events: EspSubscription<'static, System>,
    sntp: Option<EspSntp<'static>>,
}

struct AccessPoint {
    configuration: AccessPointConfiguration,
    dns_stop: Option<Arc<AtomicBool>>,
}

impl Station {
    /// The setup hotspot's state, for the HTTP server.
    pub fn portal(&self) -> Arc<Mutex<Portal>> {
        Arc::clone(&self.portal)
    }

    /// The driver's configuration now: the station's network, with the access point while open.
    fn configuration(&self) -> Configuration {
        let client = self.client.clone().unwrap_or_default();
        match &self.access_point {
            Some(ap) => Configuration::Mixed(client, ap.configuration.clone()),
            None => Configuration::Client(client),
        }
    }

    fn apply(&mut self, client: ClientConfiguration) {
        let configuration = match &self.access_point {
            Some(ap) => Configuration::Mixed(client, ap.configuration.clone()),
            None => Configuration::Client(client),
        };
        if let Err(e) = self.wifi.set_configuration(&configuration) {
            log::warn!("wifi: cannot set the configuration: {e}");
        }
    }
}

/// The station's settings for a network: WPA2-Personal at least (WPA3 when the access point
/// chooses it); an empty password asks for an open network.
fn client_configuration(settings: &WifiSettings) -> Result<ClientConfiguration, String> {
    let open = settings.password().is_empty();
    Ok(ClientConfiguration {
        ssid: settings
            .ssid()
            .try_into()
            .map_err(|_| "wifi: the network name is too long".to_string())?,
        password: settings
            .password()
            .try_into()
            .map_err(|_| "wifi: the password is too long".to_string())?,
        auth_method: if open {
            AuthMethod::None
        } else {
            AuthMethod::WPA2Personal
        },
        ..Default::default()
    })
}

/// The hotspot's interface: `172.31.255.1/24`, its DHCP server giving that address as the DNS.
fn ap_netif() -> Result<EspNetif, String> {
    let gateway = Ipv4Addr::from(portal::AP_ADDRESS);
    EspNetif::new_with_conf(&NetifConfiguration {
        ip_configuration: Some(ipv4::Configuration::Router(ipv4::RouterConfiguration {
            subnet: ipv4::Subnet {
                gateway,
                mask: ipv4::Mask(24),
            },
            dhcp_enabled: true,
            dns: Some(gateway),
            secondary_dns: None,
        })),
        ..NetifConfiguration::wifi_default_router()
    })
    .map_err(|e| format!("wifi: cannot make the hotspot's interface: {e}"))
}

/// Starts the Wi-Fi station and SNTP with the settings (`wifi: connecting` once), or the station
/// alone when the box has none and only the setup hotspot will use it. The events are sent to
/// `events`. `opening` is the portal's decision for this boot (the caller logged why a hotspot
/// never opens).
pub fn start(
    modem: Modem<'static>,
    settings: Option<&WifiSettings>,
    opening: Opening,
    events: &Sender<Event>,
) -> Result<Station, String> {
    let sysloop = EspSystemEventLoop::take().map_err(|e| format!("wifi: {e}"))?;
    // No NVS partition: ESP-IDF's `nvs_enable` is 0 (R1.4).
    let driver = WifiDriver::new(modem, sysloop.clone(), None).map_err(|e| format!("wifi: {e}"))?;
    let mut wifi = EspWifi::wrap_all(
        driver,
        EspNetif::new(esp_idf_svc::netif::NetifStack::Sta).map_err(|e| format!("wifi: {e}"))?,
        ap_netif()?,
    )
    .map_err(|e| format!("wifi: {e}"))?;
    keep_in_ram()?;
    quiet_driver_log();
    let mac = wifi
        .driver()
        .get_mac(WifiDeviceId::Sta)
        .map_err(|e| format!("wifi: cannot read the MAC address: {e}"))?;
    let name: &'static str = Box::leak(host_name(mac).into_boxed_str());
    set_host_name(&wifi, name)?;
    let client = settings.map(client_configuration).transpose()?;
    let open = settings.is_some_and(|s| s.password().is_empty());
    // Never printed: the configuration holds the password (and esp-idf-svc's debug line about it
    // stays below the log level, see `main`).
    wifi.set_configuration(&Configuration::Client(client.clone().unwrap_or_default()))
        .map_err(|e| format!("wifi: cannot set the configuration: {e}"))?;
    if open {
        log::info!("wifi: open network, no encryption");
    }

    let sender = events.clone();
    let wifi_events = sysloop
        .subscribe::<WifiEvent, _>(move |event| {
            let note = match event {
                WifiEvent::StaStarted => Some(Event::Started),
                WifiEvent::StaConnected(_) => Some(Event::Associated),
                WifiEvent::StaDisconnected(info) => Some(Event::Disconnected(info.reason())),
                WifiEvent::ApStaConnected(_) => Some(Event::PhoneJoined),
                WifiEvent::ApStaDisconnected(_) => Some(Event::PhoneLeft),
                _ => None,
            };
            if let Some(note) = note {
                let _ = sender.send(note);
            }
        })
        .map_err(|e| format!("wifi: cannot follow its events: {e}"))?;
    let sender = events.clone();
    let ip_events = sysloop
        .subscribe::<IpEvent, _>(move |event| {
            if let IpEvent::DhcpIpAssigned(assignment) = event {
                let _ = sender.send(Event::GotIp(assignment.ip()));
            }
        })
        .map_err(|e| format!("wifi: cannot follow the IP events: {e}"))?;

    ntp_from_dhcp();
    if settings.is_some() {
        log::info!("wifi: connecting");
    }
    wifi.start()
        .map_err(|e| format!("wifi: cannot start: {e}"))?;
    WIFI_STARTED.store(true, Ordering::SeqCst);
    if let Err(e) = power_save_off() {
        // The station is stopped before the flag falls: the entropy switch (R3.4) runs again only
        // with no radio of the ESP32 running.
        let _ = wifi.stop();
        WIFI_STARTED.store(false, Ordering::SeqCst);
        return Err(e);
    }
    // The clock runs from a network joined; a box with no settings starts it when a phone's
    // choice is joined.
    let sntp = settings.and_then(|_| start_clock());
    let origin = Instant::now();
    Ok(Station {
        wifi,
        name,
        portal: Arc::new(Mutex::new(Portal::new(name, opening, 0))),
        origin,
        client,
        chosen: None,
        access_point: None,
        _wifi_events: wifi_events,
        _ip_events: ip_events,
        sntp,
    })
}

/// SNTP on `pool.ntp.org`, twice: the DHCP server's time server, when it gives one, takes the
/// first place (lwIP's rule), and `pool.ntp.org` stays in the second. ESP-IDF resyncs every hour.
fn start_clock() -> Option<EspSntp<'static>> {
    let conf = SntpConf {
        servers: ["pool.ntp.org"; 2],
        ..Default::default()
    };
    match EspSntp::new_with_callback(&conf, |since_epoch| {
        // On lwIP's task: flags only, no formatting and no log line.
        if CLOCK_SYNCED_SECS.load(Ordering::SeqCst) == 0 {
            let secs = u32::try_from(since_epoch.as_secs()).unwrap_or(u32::MAX);
            CLOCK_SYNCED_SECS.store(secs.max(1), Ordering::SeqCst);
        }
        CLOCK_SET.store(true, Ordering::SeqCst);
    }) {
        Ok(sntp) => Some(sntp),
        Err(e) => {
            log::warn!("clock: cannot start SNTP: {e}");
            None
        }
    }
}

/// The address of the link, while it is up.
struct Up {
    address: Ipv4Addr,
}

/// What `run` keeps about the link between two events.
struct Link {
    backoff: Backoff,
    connected_before: bool,
    retry_at: Option<Instant>,
    /// A join of the network a phone chose is running: the driver's events are its own.
    joining: bool,
    /// The stored network's retries are paused (a phone is on the hotspot, or a join runs).
    paused: bool,
}

/// ESP-IDF's reason for the box's own `disconnect` (assoc leave): never counted as a failure.
const REASON_ASSOC_LEAVE: u16 = 8;

fn portal_ms(station: &Station) -> u64 {
    u64::try_from(station.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// `main`'s loop with a station: reconnects after the core's waits, logs the link's lines, drives
/// the setup hotspot, ends the clock wait, starts the server when the home arrives, logs the
/// network snapshot. Never returns.
pub fn run(mut station: Station, events: &Receiver<Event>) -> ! {
    let started = station.origin;
    let mut link = Link {
        backoff: Backoff::new(),
        connected_before: false,
        retry_at: None,
        joining: false,
        paused: false,
    };
    let mut up: Option<Up> = None;
    let mut server: Option<Server> = None;
    let mut snapshot_at: Option<Instant> = None;
    // The home, for the announce's `attached` (spec 102): read every `mdns::POLL_MS` once the
    // announce runs, and announced again when it changed.
    let mut home: Option<Arc<Mutex<Home>>> = None;
    let mut announced_attached: Option<bool> = None;
    let mut announce_retry_at: Option<Instant> = None;
    let mut announce_txt_failed = false;
    let clock_deadline = started + Duration::from_millis(CLOCK_WAIT_MS);
    loop {
        let now = Instant::now();
        let mut next = now + Duration::from_secs(60);
        for at in [link.retry_at, snapshot_at].into_iter().flatten() {
            next = next.min(at);
        }
        if mdns::running() {
            next = next.min(now + Duration::from_millis(mdns::POLL_MS));
        }
        if let Some(at) = announce_retry_at
            && !mdns::running()
        {
            next = next.min(at);
        }
        if !CLOCK_SET.load(Ordering::SeqCst) {
            next = next.min(clock_deadline);
        }
        if !CLOCK_SYNCED.load(Ordering::SeqCst) {
            next = next.min(now + Duration::from_millis(SYNC_LINE_POLL_MS));
        }
        // The hotspot's window, fallback and lingers are counted here.
        if lock(&station.portal).is_live() {
            next = next.min(now + Duration::from_millis(PORTAL_TICK_MS));
        }
        let event = match events.recv_timeout(next.saturating_duration_since(now)) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            // Never: the station's subscriptions hold senders for the whole run.
            Err(RecvTimeoutError::Disconnected) => None,
        };
        let now = Instant::now();
        let synced_ms = u64::from(CLOCK_SYNCED_SECS.load(Ordering::SeqCst)) * 1_000;
        if synced_ms != 0 && !CLOCK_SYNCED.swap(true, Ordering::SeqCst) {
            log::info!(
                "clock: synced, {}",
                solite_core::devices::format_iso(synced_ms)
            );
        }
        if !CLOCK_SET.load(Ordering::SeqCst) && now >= clock_deadline {
            CLOCK_SET.store(true, Ordering::SeqCst);
            log::warn!(
                "clock: not synced after {} s, dates count from 1970 until it is",
                CLOCK_WAIT_MS / 1000
            );
        }
        if link.retry_at.is_some_and(|at| now >= at) {
            link.retry_at = None;
            connect(&mut station, &mut link);
        }
        if snapshot_at.is_some_and(|at| now >= at) {
            snapshot_at = None;
            log::info!("{}", network_snapshot());
        }
        match event {
            None => {}
            Some(Event::Started) => {
                if station.client.is_some() {
                    connect(&mut station, &mut link);
                }
            }
            Some(Event::Associated) => {
                if link.joining {
                    portal_event(&station, PortalEvent::Associated);
                }
            }
            Some(Event::PhoneJoined) => portal_event(&station, PortalEvent::PhoneJoined),
            Some(Event::PhoneLeft) => portal_event(&station, PortalEvent::PhoneLeft),
            Some(Event::Disconnected(code)) => {
                up = None;
                if link.joining {
                    // A join of a phone's choice: its own events, the box's own leave left out.
                    if code != REASON_ASSOC_LEAVE {
                        portal_event(&station, PortalEvent::Disconnected(code));
                        // The driver does not retry by itself: the second attempt is ours.
                        if lock(&station.portal).is_joining() && station.wifi.connect().is_err() {
                            portal_event(&station, PortalEvent::Disconnected(0));
                        }
                    }
                } else if link.paused || station.client.is_none() {
                    // The stored network's retries are paused, or there is none to retry.
                } else if link.retry_at.is_none() {
                    // A disconnection seen while a retry already waits changes nothing.
                    let delay = link.backoff.next_delay_ms();
                    log::warn!(
                        "{}",
                        retry_line(&wifi_reason(code), link.connected_before, delay)
                    );
                    link.retry_at = Some(Instant::now() + Duration::from_millis(delay));
                }
            }
            Some(Event::GotIp(address)) => {
                if link.joining {
                    link.joining = false;
                    // The network of the phone's choice is the station's now, and its retries too.
                    link.paused = false;
                    station.client = station.chosen.take().or(station.client.take());
                    portal_event(&station, PortalEvent::Joined(address));
                } else {
                    portal_event(&station, PortalEvent::StoredJoined);
                }
                link.backoff.reset();
                link.connected_before = true;
                link.retry_at = None;
                let (channel, rssi) = station
                    .wifi
                    .driver()
                    .get_ap_info()
                    .map_or((0, 0), |info| (info.channel, info.signal_strength));
                log::info!("{}", connected_line(address, station.name, channel, rssi));
                up = Some(Up { address });
                if server.is_some() {
                    serving(address, &mut snapshot_at);
                }
            }
            Some(Event::Home(shared)) => {
                home = Some(Arc::clone(&shared.home));
                match http_server::start(shared, station.name, HTTP_PORT, station.portal()) {
                    Ok(started) => {
                        server = Some(started);
                        if let Some(link) = &up {
                            serving(link.address, &mut snapshot_at);
                        }
                    }
                    Err(e) => log::error!("serving: none ({e})"),
                }
            }
            Some(Event::NoHome(reason)) => log::error!("serving: none ({reason})"),
        }
        drive_portal(&mut station, &mut link);
        // The announce (spec 102): started on the turn that gives the box both its address and
        // its server; its `attached` follows the link. A start that fails is logged once and
        // tried again every `mdns::RETRY_MS`; a TXT that cannot be set is logged once and tried
        // again at the next poll.
        if let (true, true, Some(home)) = (up.is_some(), server.is_some(), &home) {
            let attached = lock(home).sowel_link().is_some();
            if !mdns::running() {
                if announce_retry_at.is_none_or(|at| now >= at) {
                    match mdns::start(station.name, attached) {
                        Ok(()) => announced_attached = Some(attached),
                        Err(e) => {
                            if announce_retry_at.is_none() {
                                log::warn!("{e}, tried again every {} s", mdns::RETRY_MS / 1000);
                            }
                            announce_retry_at =
                                Some(Instant::now() + Duration::from_millis(mdns::RETRY_MS));
                        }
                    }
                }
            } else if announced_attached != Some(attached) {
                match mdns::set_attached(attached) {
                    Ok(()) => {
                        announced_attached = Some(attached);
                        announce_txt_failed = false;
                    }
                    Err(e) => {
                        if !announce_txt_failed {
                            log::warn!("{e}, tried again every {} s", mdns::POLL_MS / 1000);
                        }
                        announce_txt_failed = true;
                    }
                }
            }
        }
    }
}

/// The `serving:` line; the first one schedules the network snapshot.
fn serving(address: Ipv4Addr, snapshot_at: &mut Option<Instant>) {
    static FIRST: AtomicBool = AtomicBool::new(true);
    log::info!("serving: http://{address}/");
    if FIRST.swap(false, Ordering::SeqCst) {
        *snapshot_at = Some(Instant::now() + Duration::from_millis(SNAPSHOT_AFTER_MS));
    }
}

/// Asks the driver to connect. When the request itself fails, no disconnection event follows:
/// the retry is scheduled here, after the core's wait, with the core's line (R2.1).
fn connect(station: &mut Station, link: &mut Link) {
    if link.paused || link.joining || station.client.is_none() {
        return;
    }
    if let Err(e) = station.wifi.connect() {
        let delay = link.backoff.next_delay_ms();
        let reason = format!("cannot start a connection: {e}");
        log::warn!("{}", retry_line(&reason, link.connected_before, delay));
        link.retry_at = Some(Instant::now() + Duration::from_millis(delay));
    }
}

// ---- The setup hotspot (spec 101) ----

/// Tells the portal what the driver reported.
fn portal_event(station: &Station, event: PortalEvent) {
    lock(&station.portal).on_event(event, portal_ms(station));
}

/// One turn of the hotspot: the time passes, the portal's lines are logged, its actions done.
fn drive_portal(station: &mut Station, link: &mut Link) {
    let now = portal_ms(station);
    let (actions, lines) = {
        let mut portal = lock(&station.portal);
        portal.tick(now);
        (portal.take_actions(), portal.take_lines())
    };
    // No line names the home's network or a password (the core's rule).
    for line in lines {
        log::info!("{line}");
    }
    for action in actions {
        do_action(station, link, action);
    }
    // A join that failed or timed out ends here: the driver stops trying that network.
    if link.joining && !lock(&station.portal).is_joining() {
        link.joining = false;
        station.chosen = None;
        let _ = station.wifi.disconnect();
    }
}

fn do_action(station: &mut Station, link: &mut Link, action: Action) {
    match action {
        Action::OpenAp => open_ap(station),
        Action::PauseStored => {
            link.paused = true;
            link.retry_at = None;
            let _ = station.wifi.disconnect();
        }
        Action::ResumeStored => {
            link.paused = false;
            if let Some(client) = station.client.clone() {
                station.apply(client);
                link.retry_at = Some(Instant::now());
            }
        }
        Action::Join(settings) => join(station, link, &settings),
        Action::Scan => {
            // On this thread: the driver leaves the hotspot's channel for a second or two.
            if let Some(records) = scan(&mut station.wifi) {
                portal_event(station, PortalEvent::ScanDone(records));
            }
        }
        Action::Save(settings) => {
            let saved = match crate::storage::write_text(WIFI_FILE, &settings.to_json()) {
                Ok(()) => true,
                Err(e) => {
                    log::error!("wifi-setup: cannot write the settings: {e}");
                    false
                }
            };
            portal_event(station, PortalEvent::SaveResult(saved));
        }
        Action::StartSntp => {
            if station.sntp.is_none() {
                station.sntp = start_clock();
            }
        }
        Action::CloseAp(reason) => close_ap(station, link, reason),
    }
}

/// Switches to station plus access point and starts the DNS.
fn open_ap(station: &mut Station) {
    let ssid = ap_ssid(station.name);
    let Ok(ssid) = ssid.as_str().try_into() else {
        log::error!("wifi-setup: the hotspot's name is too long");
        return;
    };
    // Open, one phone at a time, channel 1 until the station picks another (R1.5).
    let configuration = AccessPointConfiguration {
        ssid,
        channel: 1,
        auth_method: AuthMethod::None,
        max_connections: 1,
        ..Default::default()
    };
    station.access_point = Some(AccessPoint {
        configuration,
        dns_stop: None,
    });
    let configuration = station.configuration();
    if let Err(e) = station.wifi.set_configuration(&configuration) {
        log::error!("wifi-setup: cannot open the hotspot: {e}");
        station.access_point = None;
        return;
    }
    // The interface holds its address when the driver has started the access point: wait for it
    // before the DNS socket is bound to it.
    let waited = Instant::now();
    let address = Ipv4Addr::from(portal::AP_ADDRESS);
    while waited.elapsed() < Duration::from_millis(AP_ADDRESS_WAIT_MS) {
        let held = station
            .wifi
            .ap_netif()
            .get_ip_info()
            .is_ok_and(|info| info.ip == address);
        if held {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    match captive_dns::start() {
        Ok(stop) => {
            if let Some(ap) = &mut station.access_point {
                ap.dns_stop = Some(stop);
            }
        }
        Err(e) => log::warn!("{}", portal::no_dns_line(&e)),
    }
}

/// Back to the station alone: the DNS stops, the access point and its DHCP are freed.
fn close_ap(station: &mut Station, link: &mut Link, reason: CloseReason) {
    if let Some(ap) = station.access_point.take()
        && let Some(stop) = ap.dns_stop
    {
        stop.store(true, Ordering::SeqCst);
    }
    // A phone that was on the hotspot paused the stored network: it is retried again, unless a
    // chosen network was joined (it is the station's now).
    if reason != CloseReason::Joined {
        link.paused = false;
        if station.client.is_some() && link.retry_at.is_none() && !link.joining {
            link.retry_at = Some(Instant::now());
        }
    }
    let configuration = station.configuration();
    if let Err(e) = station.wifi.set_configuration(&configuration) {
        log::warn!("wifi-setup: cannot close the hotspot: {e}");
    }
}

/// Joins the network a phone chose: the stored network is let go, the station is set to the new
/// one (the access point stays) and connects.
fn join(station: &mut Station, link: &mut Link, settings: &WifiSettings) {
    link.joining = true;
    link.paused = true;
    link.retry_at = None;
    let _ = station.wifi.disconnect();
    match client_configuration(settings) {
        Ok(client) => {
            station.chosen = Some(client.clone());
            station.apply(client);
            if station.wifi.connect().is_err() {
                portal_event(station, PortalEvent::Disconnected(0));
            }
        }
        // Checked by the core already: not reachable.
        Err(_) => {
            portal_event(station, PortalEvent::Disconnected(0));
        }
    }
}

/// Scans the 2.4 GHz channels (hidden networks off) and reads at most `MAX_SCAN_RECORDS` records
/// into a buffer on the heap; the driver frees its own list by the read. `None` when the scan
/// could not run (the portal keeps its list).
#[allow(unsafe_code)]
fn scan(wifi: &mut EspWifi<'static>) -> Option<Vec<ScanRecord>> {
    wifi.start_scan(&ScanConfig::default(), true).ok()?;
    let mut records: Vec<wifi_ap_record_t> = Vec::with_capacity(MAX_SCAN_RECORDS);
    let mut count = u16::try_from(MAX_SCAN_RECORDS).unwrap_or(u16::MAX);
    // SAFETY: the buffer has room for `count` records; ESP-IDF writes at most that many and sets
    // `count` to the number written, then frees the driver's list.
    let code = unsafe { esp_wifi_scan_get_ap_records(&mut count, records.as_mut_ptr()) };
    if code != 0 {
        // SAFETY: frees the driver's list when it was not read.
        unsafe { esp_wifi_clear_ap_list() };
        return None;
    }
    // SAFETY: ESP-IDF initialised `count` records, which the capacity holds.
    unsafe { records.set_len(usize::from(count).min(MAX_SCAN_RECORDS)) };
    Some(
        records
            .iter()
            .map(|record| {
                let end = record
                    .ssid
                    .iter()
                    .position(|byte| *byte == 0)
                    .unwrap_or(record.ssid.len());
                ScanRecord {
                    ssid: record.ssid[..end].to_vec(),
                    rssi: record.rssi,
                    secure: record.authmode != wifi_auth_mode_t_WIFI_AUTH_OPEN,
                }
            })
            .collect(),
    )
}

/// The free memory with the server idle, for information (R9.1): not the network's cost.
fn network_snapshot() -> String {
    let now = memory::read();
    let (psram_free, psram_total) = now.psram.map_or((0, 0), |p| (p.free, p.total));
    format!(
        "memory-network: internal {} KB free (largest block {} KB), psram {} KB free of {} KB",
        now.internal_free / 1024,
        now.internal_largest / 1024,
        psram_free / 1024,
        psram_total / 1024
    )
}
