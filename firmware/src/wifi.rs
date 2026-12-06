//! The radio image's Wi-Fi link (feature `radio`, spec 023 R1 to R3): the station built from
//! `/data/wifi.json` with no copy in NVS, its retries, and its part of the serving loop
//! (`serving::run`, spec 109 R8). The rules (settings, waits, reasons, lines) are the core's
//! (`solite_core::network`, spec 022); this file gives them ESP-IDF. The setup hotspot (spec 101)
//! is the core's `Portal`: the link's turn feeds it the driver's events and the time, and does
//! what its actions say (the access point, the scan, the join, the write of `wifi.json`, the DNS
//! thread).

use std::ffi::CString;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::{EspSubscription, EspSystemEventLoop, System};
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::ipv4;
use esp_idf_svc::netif::{EspNetif, IpEvent, NetifConfiguration};
use esp_idf_svc::sys::{
    esp_log_level_set, esp_log_level_t_ESP_LOG_WARN, esp_netif_set_hostname,
    esp_wifi_clear_ap_list, esp_wifi_scan_get_ap_records, esp_wifi_set_ps, esp_wifi_set_storage,
    wifi_ap_record_t, wifi_auth_mode_t_WIFI_AUTH_OPEN, wifi_ps_type_t_WIFI_PS_NONE,
    wifi_storage_t_WIFI_STORAGE_RAM,
};
use esp_idf_svc::wifi::config::ScanConfig;
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, ClientConfiguration, Configuration, EspWifi, WifiDriver,
    WifiEvent,
};
use solite_core::devices::lock;
use solite_core::network::{
    Backoff, WifiSettings, ap_ssid, connected_line, retry_line, wifi_reason,
};
use solite_core::portal::{
    self, Action, CloseReason, Event as PortalEvent, MAX_SCAN_RECORDS, Opening, Portal, ScanRecord,
};

use crate::captive_dns;
use crate::console::WIFI_FILE;
use crate::serving::{Change, Event};

/// Set once the station has started: the ESP32's random generator is then fed by its radio, and
/// the entropy switch of spec 021 must not run (R3.4).
pub static WIFI_STARTED: AtomicBool = AtomicBool::new(false);
/// While the setup hotspot is live, the loop looks at it this often, in ms.
const PORTAL_TICK_MS: u64 = 250;
/// The hotspot's interface is waited for this long before its DNS socket is made, in ms.
const AP_ADDRESS_WAIT_MS: u64 = 3_000;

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

/// The station and its event subscriptions, kept for the whole run.
pub struct Station {
    wifi: EspWifi<'static>,
    name: &'static str,
    /// The setup hotspot's state, shared with the HTTP server (never behind the home's lock).
    portal: Arc<Mutex<Portal>>,
    /// The portal's clock starts here: the station's start, or the boot when the Wi-Fi starts
    /// after the Ethernet (its window counts from the power-on).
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
}

struct AccessPoint {
    configuration: AccessPointConfiguration,
    dns_stop: Option<Arc<AtomicBool>>,
}

impl Station {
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

/// What the station starts with (one argument, so no argument of `start` is passed on the stack,
/// D130).
pub struct Start {
    /// The box's name (`serving::box_name`, the same on both links).
    pub name: &'static str,
    /// The setup hotspot's state, shared with the HTTP server: set to this boot's decision.
    pub portal: Arc<Mutex<Portal>>,
    pub settings: Option<WifiSettings>,
    /// The portal's decision for this boot (the caller logged why a hotspot never opens).
    pub opening: Opening,
    /// The origin of the portal's clock.
    pub origin: Instant,
}

/// Starts the Wi-Fi station with the settings (`wifi: connecting` once), or the station alone
/// when the box has none and only the setup hotspot will use it. The events are sent to
/// `events`; the address events of another interface (the Ethernet's) are left out. The system
/// event loop is the one `run_radio` took.
pub fn start(
    modem: Modem<'static>,
    sysloop: &EspSystemEventLoop,
    start: Start,
    events: &Sender<Event>,
) -> Result<Station, String> {
    let Start {
        name,
        portal,
        settings,
        opening,
        origin,
    } = start;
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
    set_host_name(&wifi, name)?;
    let client = settings.as_ref().map(client_configuration).transpose()?;
    let open = settings.as_ref().is_some_and(|s| s.password().is_empty());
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
    // Only the station's own address: the event loop is shared with the Ethernet's interface.
    let station_netif = wifi.sta_netif().handle() as usize;
    let ip_events = sysloop
        .subscribe::<IpEvent, _>(move |event| {
            if let IpEvent::DhcpIpAssigned(assignment) = event
                && assignment.netif_handle() as usize == station_netif
            {
                let _ = sender.send(Event::GotIp(assignment.ip()));
            }
        })
        .map_err(|e| format!("wifi: cannot follow the IP events: {e}"))?;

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
    *lock(&portal) = Portal::new(name, opening, 0);
    Ok(Station {
        wifi,
        name,
        portal,
        origin,
        client,
        chosen: None,
        access_point: None,
        _wifi_events: wifi_events,
        _ip_events: ip_events,
    })
}

/// What the Wi-Fi keeps about its retries between two events.
struct Retries {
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

/// The Wi-Fi's part of the serving loop: the station and its retries.
pub struct Wifi {
    station: Station,
    retries: Retries,
}

impl Wifi {
    pub fn new(station: Station) -> Wifi {
        Wifi {
            station,
            retries: Retries {
                backoff: Backoff::new(),
                connected_before: false,
                retry_at: None,
                joining: false,
                paused: false,
            },
        }
    }

    /// When the link has something to do next: a retry, the hotspot's tick.
    pub fn next_at(&self, now: Instant) -> Option<Instant> {
        let tick = lock(&self.station.portal)
            .is_live()
            .then(|| now + Duration::from_millis(PORTAL_TICK_MS));
        match (self.retries.retry_at, tick) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// One turn of the serving loop: reconnects after the core's waits, logs the link's lines,
    /// drives the setup hotspot; says whether the box got or lost its address.
    pub fn turn(&mut self, event: Option<&Event>, now: Instant) -> Change {
        let Wifi { station, retries } = self;
        if retries.retry_at.is_some_and(|at| now >= at) {
            retries.retry_at = None;
            connect(station, retries);
        }
        let change = match event {
            Some(Event::Started) => {
                if station.client.is_some() {
                    connect(station, retries);
                }
                Change::Same
            }
            Some(Event::Associated) => {
                if retries.joining {
                    portal_event(station, PortalEvent::Associated);
                }
                Change::Same
            }
            Some(Event::PhoneJoined) => {
                portal_event(station, PortalEvent::PhoneJoined);
                Change::Same
            }
            Some(Event::PhoneLeft) => {
                portal_event(station, PortalEvent::PhoneLeft);
                Change::Same
            }
            Some(Event::Disconnected(code)) => {
                let code = *code;
                if retries.joining {
                    // A join of a phone's choice: its own events, the box's own leave left out.
                    if code != REASON_ASSOC_LEAVE {
                        portal_event(station, PortalEvent::Disconnected(code));
                        // The driver does not retry by itself: the second attempt is ours.
                        if lock(&station.portal).is_joining() && station.wifi.connect().is_err() {
                            portal_event(station, PortalEvent::Disconnected(0));
                        }
                    }
                } else if retries.paused || station.client.is_none() {
                    // The stored network's retries are paused, or there is none to retry.
                } else if retries.retry_at.is_none() {
                    // A disconnection seen while a retry already waits changes nothing.
                    let delay = retries.backoff.next_delay_ms();
                    log::warn!(
                        "{}",
                        retry_line(&wifi_reason(code), retries.connected_before, delay)
                    );
                    retries.retry_at = Some(Instant::now() + Duration::from_millis(delay));
                }
                Change::Down
            }
            Some(Event::GotIp(address)) => {
                let address = *address;
                if retries.joining {
                    retries.joining = false;
                    // The network of the phone's choice is the station's now, and its retries too.
                    retries.paused = false;
                    station.client = station.chosen.take().or(station.client.take());
                    portal_event(station, PortalEvent::Joined(address));
                } else {
                    portal_event(station, PortalEvent::StoredJoined);
                }
                retries.backoff.reset();
                retries.connected_before = true;
                retries.retry_at = None;
                let (channel, rssi) = station
                    .wifi
                    .driver()
                    .get_ap_info()
                    .map_or((0, 0), |info| (info.channel, info.signal_strength));
                log::info!("{}", connected_line(address, station.name, channel, rssi));
                Change::Up(address)
            }
            _ => Change::Same,
        };
        drive_portal(station, retries);
        change
    }
}

/// Asks the driver to connect. When the request itself fails, no disconnection event follows:
/// the retry is scheduled here, after the core's wait, with the core's line (R2.1).
fn connect(station: &mut Station, link: &mut Retries) {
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
fn drive_portal(station: &mut Station, link: &mut Retries) {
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

fn do_action(station: &mut Station, link: &mut Retries, action: Action) {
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
        // The serving loop starts SNTP at the link's first address: the join's address is one.
        Action::StartSntp => {}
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
fn close_ap(station: &mut Station, link: &mut Retries, reason: CloseReason) {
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
fn join(station: &mut Station, link: &mut Retries, settings: &WifiSettings) {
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
