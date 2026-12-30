//! The radio image's serving loop (spec 109 R8), on whichever link is up: `main` runs it for good
//! once the link is started, in normal and safe mode. It feeds the active link (Wi-Fi or
//! Ethernet) its events and its time, starts SNTP at the first address, ends the clock wait,
//! starts the HTTP server and the live seat when the home arrives, logs the network snapshot,
//! runs the mDNS announce and its `solite.local` alias, and shows the active link in
//! `GET /system/resources`. The link's own rules are in `wifi.rs` and `ethernet.rs`; the
//! decisions are the core's (`solite_core::network`).

use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::sntp::{EspSntp, SntpConf};
use esp_idf_svc::sys::{esp_mac_type_t_ESP_MAC_WIFI_STA, esp_read_mac};
use solite_core::NetworkResources;
use solite_core::devices::lock;
use solite_core::home::Home;
use solite_core::network::{
    Alias, AliasAnswer, AliasStep, EthernetStep, Link, NO_ADDRESS_LINE, WifiWatch, host_name,
};
use solite_core::portal::{Opening, Portal};

use crate::ethernet::Ethernet;
use crate::http_server::{self, Server};
use crate::mdns;
use crate::memory;
use crate::radio_engine::{self, Shared};
use crate::wifi::{self, Wifi};

/// The saver's gate (spec 023 R3.2): set by the first SNTP sync or `CLOCK_WAIT_MS` after the
/// link's start, whichever comes first; set at once when the core says so (`clock_set_at_once`).
pub static CLOCK_SET: AtomicBool = AtomicBool::new(false);
/// Set by the first SNTP sync: its line is logged once, by the loop.
static CLOCK_SYNCED: AtomicBool = AtomicBool::new(false);
/// The time of the first SNTP sync, in s since the epoch (0 until then; 32 bits, the ESP32 has no
/// 64-bit atomics; enough until 2106): the callback runs on lwIP's task, whose stack is small, so
/// it only stores it and the loop formats the line.
static CLOCK_SYNCED_SECS: AtomicU32 = AtomicU32::new(0);
/// How often the loop looks for the first sync's line while the clock is not synced, in ms.
const SYNC_LINE_POLL_MS: u64 = 1_000;
/// The engine's saves wait at most this long for the clock, from the link's start, in ms.
pub const CLOCK_WAIT_MS: u64 = 20_000;
/// The `memory-network:` snapshot is logged this long after the first `serving:` line, in ms.
const SNAPSHOT_AFTER_MS: u64 = 10_000;
/// The server's port.
pub const HTTP_PORT: u16 = 80;

/// What wakes the loop: the links' events, and the engine's home.
pub enum Event {
    /// The Wi-Fi station started.
    Started,
    /// The station associated with its network (no address yet).
    Associated,
    Disconnected(u16),
    /// The station's address (another interface's is never sent as this).
    GotIp(Ipv4Addr),
    /// A phone joined the setup hotspot, or left it.
    PhoneJoined,
    PhoneLeft,
    /// The Ethernet's link went up or down.
    EthUp,
    EthDown,
    /// The Ethernet interface's address.
    EthGotIp(Ipv4Addr),
    /// The engine has loaded the home: the server can start.
    Home(Shared),
    /// The engine stopped before it had a home.
    NoHome(String),
}

/// What a link's turn says about the box's address.
pub enum Change {
    Same,
    Up(Ipv4Addr),
    Down,
}

/// The link the loop serves on.
pub enum Active {
    Wifi(Box<Wifi>),
    Ethernet(Box<Ethernet>),
    /// No link could be started: the server still starts, nothing reaches it.
    Idle,
}

impl Active {
    fn status(&self) -> Option<NetworkResources> {
        match self {
            Active::Wifi(_) => Some(NetworkResources::of(Link::Wifi, None)),
            Active::Ethernet(eth) => Some(NetworkResources::of(Link::Ethernet, eth.speed_mbps())),
            Active::Idle => None,
        }
    }
}

/// What the Wi-Fi needs if it starts later in an Ethernet boot (no address at a first install,
/// spec 109 R8): the modem, the shared event loop and the events' sender.
pub struct WifiLater {
    pub modem: Modem<'static>,
    pub sysloop: EspSystemEventLoop,
    pub sender: Sender<Event>,
}

/// What the loop keeps for the whole run.
pub struct Base {
    pub name: &'static str,
    /// The setup hotspot's state, shared with the HTTP server (never behind the home's lock):
    /// the Wi-Fi's while it runs, a closed one on Ethernet.
    pub portal: Arc<Mutex<Portal>>,
    /// The boot, the origin of the first account's window and of `wifi_watch`'s milliseconds.
    pub boot: Instant,
    /// The way back to the cable for a box a lost cable put on Wi-Fi (the core's rule).
    pub wifi_watch: WifiWatch,
}

impl Base {
    /// On Wi-Fi, what a turn says of the address goes to the watch of the lost cable; the box
    /// restarts when it asks to try the cable again.
    fn wifi_turn(&mut self, change: &Change, now: Instant) {
        let since_boot = now.saturating_duration_since(self.boot).as_millis();
        let ms = u64::try_from(since_boot).unwrap_or(u64::MAX);
        match change {
            Change::Same => {}
            Change::Up(_) => self.wifi_watch.address(),
            Change::Down => self.wifi_watch.lost(ms),
        }
        if self.wifi_watch.step(ms) {
            log::warn!("{}", solite_core::network::WIFI_ALONE_LINE);
            crate::supervisor::cable_retry_restart("no Wi-Fi address for 10 min, the cable tried");
        }
    }
}

/// The box's name, `solite-<6 hex>`, from the Wi-Fi station's MAC address read from the eFuse,
/// without starting the Wi-Fi: the same on both links (spec 109 R8).
#[allow(unsafe_code)]
pub fn box_name() -> Result<&'static str, String> {
    let mut mac = [0u8; 6];
    // SAFETY: the buffer holds the 6 bytes ESP-IDF writes for a station MAC.
    let code = unsafe { esp_read_mac(mac.as_mut_ptr(), esp_mac_type_t_ESP_MAC_WIFI_STA) };
    if code != 0 {
        return Err(format!(
            "network: cannot read the MAC address (error {code})"
        ));
    }
    Ok(Box::leak(host_name(mac).into_boxed_str()))
}

/// Starts lwIP's TCP/IP task and ESP-IDF's network interfaces, once, before any lwIP or SNTP
/// call (`ntp_from_dhcp` posts to that task and aborts without it). A second call (the links'
/// `EspNetif`s make one) changes nothing.
#[allow(unsafe_code)]
pub fn init_stack() -> Result<(), String> {
    // SAFETY: takes no argument; ESP-IDF starts the TCP/IP task when it is not running yet.
    let code = unsafe { esp_idf_svc::sys::esp_netif_init() };
    if code == 0 {
        Ok(())
    } else {
        Err(format!(
            "network: cannot start the TCP/IP stack (error {code})"
        ))
    }
}

/// The time server the DHCP server gives (option 42) is taken when it gives one (spec 023 R3.1),
/// on either link: called after `init_stack` and before any DHCP client starts.
#[allow(unsafe_code)]
pub fn ntp_from_dhcp() {
    // SAFETY: takes a flag; called before the DHCP clients start, as ESP-IDF asks.
    unsafe { esp_idf_svc::sys::esp_sntp_servermode_dhcp(true) };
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

/// The announce's state between two turns (spec 102).
#[derive(Default)]
struct Announce {
    attached: Option<bool>,
    retry_at: Option<Instant>,
    txt_failed: bool,
}

/// The loop's state.
struct Serving {
    base: Base,
    active: Active,
    later: Option<WifiLater>,
    up: Option<Ipv4Addr>,
    server: Option<Server>,
    snapshot_at: Option<Instant>,
    /// The home, for the announce's `attached` and the active link's status.
    home: Option<Arc<Mutex<Home>>>,
    announce: Announce,
    alias: Alias,
    sntp: Option<EspSntp<'static>>,
}

/// The loop, for good. `later` is the Wi-Fi's hardware when the active link is Ethernet.
pub fn run(active: Active, later: Option<WifiLater>, base: Base, events: &Receiver<Event>) -> ! {
    let started = Instant::now();
    let clock_deadline = started + Duration::from_millis(CLOCK_WAIT_MS);
    let mut serving = Serving {
        base,
        active,
        later,
        up: None,
        server: None,
        snapshot_at: None,
        home: None,
        announce: Announce::default(),
        alias: Alias::new(),
        sntp: None,
    };
    loop {
        let now = Instant::now();
        let mut next = now + Duration::from_secs(60);
        let link_at = match &serving.active {
            Active::Wifi(wifi) => {
                let base = &serving.base;
                let retry = base
                    .wifi_watch
                    .next_at()
                    .map(|at| base.boot + Duration::from_millis(at));
                [wifi.next_at(now), retry].into_iter().flatten().min()
            }
            Active::Ethernet(eth) => eth.next_at(),
            Active::Idle => None,
        };
        for at in [link_at, serving.snapshot_at].into_iter().flatten() {
            next = next.min(at);
        }
        if mdns::running() {
            next = next.min(now + Duration::from_millis(mdns::POLL_MS));
        }
        if let Some(at) = serving.announce.retry_at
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
        let event = match events.recv_timeout(next.saturating_duration_since(now)) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            // Never: the links' subscriptions hold senders for the whole run.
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
        if serving.snapshot_at.is_some_and(|at| now >= at) {
            serving.snapshot_at = None;
            log::info!("{}", network_snapshot());
        }
        let change = serving.link_turn(event.as_ref(), now);
        match event {
            Some(Event::Home(shared)) => serving.start_server(shared),
            Some(Event::NoHome(reason)) => log::error!("serving: none ({reason})"),
            _ => {}
        }
        match change {
            Change::Same => {}
            Change::Down => serving.up = None,
            Change::Up(address) => serving.on_address(address),
        }
        serving.announce_turn(now);
    }
}

impl Serving {
    /// The active link's turn, and what its watch asks for (Ethernet).
    fn link_turn(&mut self, event: Option<&Event>, now: Instant) -> Change {
        let (change, step) = match &mut self.active {
            Active::Wifi(wifi) => {
                let change = wifi.turn(event, now);
                self.base.wifi_turn(&change, now);
                (change, EthernetStep::Stay)
            }
            Active::Ethernet(eth) => {
                let (change, step) = eth.turn(event, now);
                if matches!(event, Some(Event::EthUp | Event::EthDown)) {
                    self.show_status();
                }
                (change, step)
            }
            Active::Idle => (Change::Same, EthernetStep::Stay),
        };
        match step {
            EthernetStep::Stay => change,
            EthernetStep::RestartOnWifi => {
                log::warn!("{}", solite_core::network::CABLE_LOST_LINE);
                crate::supervisor::cable_lost_restart("no Ethernet link for 60 s");
                change
            }
            EthernetStep::RestartNoAddress => {
                log::warn!("{}", solite_core::network::NO_ADDRESS_RESTART_LINE);
                crate::supervisor::cable_lost_restart("no Ethernet address for 60 s");
                change
            }
            EthernetStep::NoAddressYet => {
                log::warn!("{}", solite_core::network::NO_ADDRESS_YET_LINE);
                change
            }
            EthernetStep::OpenWifiSetup => {
                log::warn!("{NO_ADDRESS_LINE}");
                self.open_wifi_setup();
                Change::Down
            }
        }
    }

    /// No address at a first install (spec 109 R8): the Ethernet is stopped and freed, the PHY
    /// powered off, and the Wi-Fi started with its setup hotspot open at once, its window counted
    /// from the boot.
    fn open_wifi_setup(&mut self) {
        let Some(later) = self.later.take() else {
            return;
        };
        if let Active::Ethernet(eth) = std::mem::replace(&mut self.active, Active::Idle) {
            eth.stop();
        }
        // The Wi-Fi's radio feeds the generator from its start: the entropy source goes off first.
        radio_engine::release_entropy();
        let start = wifi::Start {
            name: self.base.name,
            portal: Arc::clone(&self.base.portal),
            settings: None,
            opening: Opening::Now,
            origin: self.base.boot,
        };
        match wifi::start(later.modem, &later.sysloop, start, &later.sender) {
            Ok(station) => self.active = Active::Wifi(Box::new(Wifi::new(station))),
            Err(e) => log::error!("{e}, no link started"),
        }
        self.show_status();
    }

    fn start_server(&mut self, shared: Shared) {
        self.home = Some(Arc::clone(&shared.home));
        self.show_status();
        let portal = Arc::clone(&self.base.portal);
        match http_server::start(shared, self.base.name, HTTP_PORT, portal) {
            Ok(started) => {
                self.server = Some(started);
                if let Some(address) = self.up {
                    serving_line(address, &mut self.snapshot_at);
                }
            }
            Err(e) => log::error!("serving: none ({e})"),
        }
    }

    /// The active link's status in the home, for `GET /system/resources`.
    fn show_status(&self) {
        if let (Some(home), Some(status)) = (&self.home, self.active.status()) {
            lock(home).set_network(status);
        }
    }

    fn on_address(&mut self, address: Ipv4Addr) {
        self.up = Some(address);
        // The clock runs from a network joined, on either link.
        if self.sntp.is_none() {
            self.sntp = start_clock();
        }
        if self.server.is_some() {
            serving_line(address, &mut self.snapshot_at);
        }
        if mdns::running() {
            self.alias_turn(address);
        }
    }

    /// The `solite.local` alias at a new address (the core decides).
    fn alias_turn(&mut self, address: Ipv4Addr) {
        let result = match self.alias.on_address(address) {
            AliasStep::Keep => Ok(()),
            AliasStep::Move => mdns::move_alias(address),
            AliasStep::Query => {
                let answer = mdns::query_alias();
                match self.alias.answered(answer, address, self.base.name) {
                    AliasAnswer::Add => mdns::add_alias(address),
                    AliasAnswer::Taken(line) => {
                        log::info!("{line}");
                        Ok(())
                    }
                }
            }
        };
        if let Err(e) = result {
            log::warn!("{e}");
            self.alias.failed();
        }
    }

    /// The announce (spec 102): started on the turn that gives the box both its address and its
    /// server; its `attached` follows the link. A start that fails is logged once and tried again
    /// every `mdns::RETRY_MS`; a TXT that cannot be set is logged once and tried again at the
    /// next poll.
    fn announce_turn(&mut self, now: Instant) {
        let (Some(address), true, Some(home)) = (self.up, self.server.is_some(), &self.home) else {
            return;
        };
        let attached = lock(home).sowel_link().is_some();
        let announce = &mut self.announce;
        if !mdns::running() {
            if announce.retry_at.is_none_or(|at| now >= at) {
                match mdns::start(self.base.name, attached) {
                    Ok(()) => {
                        announce.attached = Some(attached);
                        // The alias of the address the box already holds.
                        self.alias_turn(address);
                    }
                    Err(e) => {
                        if announce.retry_at.is_none() {
                            log::warn!("{e}, tried again every {} s", mdns::RETRY_MS / 1000);
                        }
                        announce.retry_at =
                            Some(Instant::now() + Duration::from_millis(mdns::RETRY_MS));
                    }
                }
            }
        } else if announce.attached != Some(attached) {
            match mdns::set_attached(attached) {
                Ok(()) => {
                    announce.attached = Some(attached);
                    announce.txt_failed = false;
                }
                Err(e) => {
                    if !announce.txt_failed {
                        log::warn!("{e}, tried again every {} s", mdns::POLL_MS / 1000);
                    }
                    announce.txt_failed = true;
                }
            }
        }
    }
}

/// The `serving:` line; the first one schedules the network snapshot.
fn serving_line(address: Ipv4Addr, snapshot_at: &mut Option<Instant>) {
    static FIRST: AtomicBool = AtomicBool::new(true);
    log::info!("serving: http://{address}/");
    if FIRST.swap(false, Ordering::SeqCst) {
        *snapshot_at = Some(Instant::now() + Duration::from_millis(SNAPSHOT_AFTER_MS));
    }
}

/// The free memory with the server idle, for information (spec 023 R9.1): not the network's
/// cost.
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
