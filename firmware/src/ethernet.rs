//! The radio image's Ethernet link (spec 109): the Dongle Max's IP101 PHY on the ESP32's RMII
//! (PHY address 1, MDC 23, MDIO 18, the 50 MHz clock in on GPIO0), powered by GPIO5 high. The
//! PHY is powered and the EMAC started at boot for the cable test (`auto`) or the link
//! (`ethernet`); DHCP gives the address, with the box's name as host name. When the choice is
//! Wi-Fi, the driver is stopped and freed (its DMA buffers given back) and GPIO5 driven low
//! before the Wi-Fi starts. The rules (the choice, the lost cable, no address at a first install,
//! the lines) are the core's (`solite_core::network`); this file gives them ESP-IDF.

#![allow(unsafe_code)]

use std::ffi::CString;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use esp_idf_svc::eth::{EspEth, EthDriver, EthEvent, RmiiClockConfig, RmiiEth, RmiiEthChipset};
use esp_idf_svc::eventloop::{EspSubscription, EspSystemEventLoop, System};
use esp_idf_svc::hal::gpio::{
    Gpio0, Gpio5, Gpio18, Gpio19, Gpio21, Gpio22, Gpio23, Gpio25, Gpio26, Gpio27, Output, PinDriver,
};
use esp_idf_svc::hal::mac::MAC;
use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::netif::{EspNetif, IpEvent, NetifConfiguration};
use esp_idf_svc::sys::{
    esp, esp_eth_get_mac_instance, esp_eth_get_phy_instance, esp_eth_handle_t,
    esp_eth_io_cmd_t_ETH_CMD_G_DUPLEX_MODE, esp_eth_io_cmd_t_ETH_CMD_G_SPEED, esp_eth_ioctl,
    esp_eth_mac_t, esp_eth_phy_t, esp_netif_set_hostname,
};
use solite_core::network::{
    CABLE_WAIT_MS, EthernetStep, EthernetWatch, LINK_DOWN_LINE, Speed, ethernet_address_line,
    link_up_line,
};

use crate::serving::{Change, Event};

/// The PHY's address on the MDIO bus.
const PHY_ADDRESS: u32 = 1;
/// The PHY is given this long after GPIO5 goes high before the EMAC talks to it (the probe's).
const POWER_SETTLE_MS: u64 = 100;
/// The cable test looks at the link this often, in milliseconds.
const LINK_POLL_MS: u64 = 100;

/// The pins and the MAC the Ethernet takes from the peripherals (taken once, in `run_radio`).
pub struct Hardware {
    pub mac: MAC<'static>,
    pub power: Gpio5<'static>,
    pub clock: Gpio0<'static>,
    pub mdc: Gpio23<'static>,
    pub mdio: Gpio18<'static>,
    pub rxd0: Gpio25<'static>,
    pub rxd1: Gpio26<'static>,
    pub crs_dv: Gpio27<'static>,
    pub txd0: Gpio19<'static>,
    pub txd1: Gpio22<'static>,
    pub tx_en: Gpio21<'static>,
}

/// The running Ethernet: the driver and its interface, the PHY's power pin, the events followed,
/// and the core's watch once the link is the box's.
pub struct Ethernet {
    eth: EspEth<'static, RmiiEth>,
    /// Deleted after the driver's drop (`stop`).
    parts: Parts,
    power: PinDriver<'static, Output>,
    _eth_events: EspSubscription<'static, System>,
    _ip_events: EspSubscription<'static, System>,
    watch: Option<EthernetWatch>,
    /// The monotonic origin of the watch's milliseconds: the boot.
    boot: Instant,
    speed: Option<Speed>,
}

/// The MAC and PHY objects the driver was built from. esp-idf-svc's drop uninstalls the driver
/// (`esp_eth_driver_uninstall`) but never deletes them, and ESP-IDF leaves that to the caller: the
/// MAC object holds the DMA descriptors and buffers and its receive task's stack, about 15 KB of
/// internal RAM (13 KB were missing after a Wi-Fi boot on the box, 2026-12-06).
struct Parts {
    mac: *mut esp_eth_mac_t,
    phy: *mut esp_eth_phy_t,
}

impl Parts {
    /// The objects of the installed driver `handle`.
    fn of(handle: esp_eth_handle_t) -> Parts {
        let mut mac: *mut esp_eth_mac_t = std::ptr::null_mut();
        let mut phy: *mut esp_eth_phy_t = std::ptr::null_mut();
        // SAFETY: the handle is the live driver's; each call writes one pointer.
        unsafe {
            esp_eth_get_mac_instance(handle, &mut mac);
            esp_eth_get_phy_instance(handle, &mut phy);
        }
        Parts { mac, phy }
    }

    /// Deletes both objects: only once the driver is uninstalled (dropped).
    fn free(self) {
        // SAFETY: the pointers are the objects ESP-IDF made for the driver, which is uninstalled
        // (it deinitialised them and holds them no more); each `del` frees its own object once.
        unsafe {
            if let Some(del) = self.phy.as_ref().and_then(|phy| phy.del) {
                del(self.phy);
            }
            if let Some(del) = self.mac.as_ref().and_then(|mac| mac.del) {
                del(self.mac);
            }
        }
    }
}

/// GPIO5 driven low for the rest of the run: the PHY off on a boot that does not use the Ethernet
/// (the choice `wifi`, `auto` after a lost cable, no system event loop). A failure is logged.
pub fn keep_off(power: Gpio5<'static>) {
    match PinDriver::output(power) {
        Ok(mut power) => {
            power_off(&mut power);
            // A dropped driver would let the pin float.
            std::mem::forget(power);
        }
        Err(e) => log::warn!("ethernet: gpio5: {e}"),
    }
}

/// The running driver, its interface and its subscriptions, before the `Ethernet` holds them.
type Running = (
    EspEth<'static, RmiiEth>,
    EspSubscription<'static, System>,
    EspSubscription<'static, System>,
);

/// Powers the PHY (GPIO5 high), starts the EMAC with DHCP and the host name `name`, and sends the
/// link's events and its address to `events`. The address events of another interface (the
/// Wi-Fi's) are left out. On an error, what was made is freed and the PHY powered off.
pub fn start(
    hardware: Hardware,
    sysloop: &EspSystemEventLoop,
    name: &str,
    events: &Sender<Event>,
    boot: Instant,
) -> Result<Ethernet, String> {
    let mut power =
        PinDriver::output(hardware.power).map_err(|e| format!("ethernet: gpio5: {e}"))?;
    let fail = |mut power: PinDriver<'static, Output>, e: String| {
        power_off(&mut power);
        std::mem::forget(power);
        Err(e)
    };
    if let Err(e) = power.set_high() {
        return fail(power, format!("ethernet: cannot power the PHY: {e}"));
    }
    std::thread::sleep(Duration::from_millis(POWER_SETTLE_MS));
    let driver = EthDriver::new_rmii(
        hardware.mac,
        hardware.rxd0,
        hardware.rxd1,
        hardware.crs_dv,
        hardware.mdc,
        hardware.txd1,
        hardware.tx_en,
        hardware.txd0,
        hardware.mdio,
        RmiiClockConfig::Input(hardware.clock),
        None::<Gpio5<'static>>,
        RmiiEthChipset::IP101,
        Some(PHY_ADDRESS),
        sysloop.clone(),
    );
    let driver = match driver {
        Ok(driver) => driver,
        Err(e) => return fail(power, format!("ethernet: cannot start the driver: {e}")),
    };
    let parts = Parts::of(driver.handle());
    // The rest owns the driver: on an error it is dropped (uninstalled) before its objects go.
    match run(driver, sysloop, name, events) {
        Ok((eth, eth_events, ip_events)) => Ok(Ethernet {
            eth,
            parts,
            power,
            _eth_events: eth_events,
            _ip_events: ip_events,
            watch: None,
            boot,
            speed: None,
        }),
        Err(e) => {
            parts.free();
            fail(power, e)
        }
    }
}

/// The interface, the host name, the subscriptions and the start, on an installed driver.
fn run(
    driver: EthDriver<'static, RmiiEth>,
    sysloop: &EspSystemEventLoop,
    name: &str,
    events: &Sender<Event>,
) -> Result<Running, String> {
    // The default Ethernet interface (`ETH_DEF`): the mDNS component follows it by that key.
    let netif = EspNetif::new_with_conf(&NetifConfiguration::eth_default_client())
        .map_err(|e| format!("ethernet: cannot make its interface: {e}"))?;
    let mut eth =
        EspEth::wrap_all(driver, netif).map_err(|e| format!("ethernet: cannot wrap it: {e}"))?;
    set_host_name(&eth, name)?;
    let handle = eth.netif().handle() as usize;

    let sender = events.clone();
    let eth_events = sysloop
        .subscribe::<EthEvent, _>(move |event| {
            let note = match event {
                EthEvent::Connected(_) => Some(Event::EthUp),
                EthEvent::Disconnected(_) => Some(Event::EthDown),
                _ => None,
            };
            if let Some(note) = note {
                let _ = sender.send(note);
            }
        })
        .map_err(|e| format!("ethernet: cannot follow its events: {e}"))?;
    let sender = events.clone();
    let ip_events = sysloop
        .subscribe::<IpEvent, _>(move |event| {
            if let IpEvent::DhcpIpAssigned(assignment) = event
                && assignment.netif_handle() as usize == handle
            {
                let _ = sender.send(Event::EthGotIp(assignment.ip()));
            }
        })
        .map_err(|e| format!("ethernet: cannot follow the IP events: {e}"))?;
    eth.start()
        .map_err(|e| format!("ethernet: cannot start: {e}"))?;
    Ok((eth, eth_events, ip_events))
}

/// GPIO5 low: the PHY off.
fn power_off(power: &mut PinDriver<'static, Output>) {
    if let Err(e) = power.set_low() {
        log::warn!("ethernet: cannot power the PHY off: {e}");
    }
}

/// Gives the Ethernet interface its DHCP host name, before DHCP starts.
fn set_host_name(eth: &EspEth<'static, RmiiEth>, name: &str) -> Result<(), String> {
    let name = CString::new(name).map_err(|e| e.to_string())?;
    // SAFETY: the interface handle is the live Ethernet interface owned by `eth`; ESP-IDF copies
    // the NUL-terminated name, which outlives the call.
    let code = unsafe { esp_netif_set_hostname(eth.netif().handle(), name.as_ptr()) };
    if code == 0 {
        Ok(())
    } else {
        Err(format!("ethernet: cannot set the host name (error {code})"))
    }
}

impl Ethernet {
    /// The cable test (choice `auto`): true when the link comes up within `CABLE_WAIT_MS`.
    pub fn wait_link(&self) -> bool {
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(CABLE_WAIT_MS) {
            if self.eth.is_connected().unwrap_or(false) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(LINK_POLL_MS));
        }
        false
    }

    /// The link is the box's: the core's watch starts (the lost cable, no address).
    pub fn arm(&mut self, watch: EthernetWatch) {
        self.watch = Some(watch);
    }

    /// Stops the driver and frees it all (the driver, its interface and glue, the subscriptions,
    /// then the MAC and PHY objects with the DMA buffers and the receive task), and powers the PHY
    /// off (GPIO5 low, kept low): before the Wi-Fi starts.
    pub fn stop(self) {
        let Ethernet {
            mut eth,
            parts,
            mut power,
            _eth_events,
            _ip_events,
            ..
        } = self;
        if let Err(e) = eth.stop() {
            log::warn!("ethernet: cannot stop: {e}");
        }
        drop(_ip_events);
        drop(_eth_events);
        // Detaches the interface, uninstalls the driver, destroys the interface.
        drop(eth);
        parts.free();
        power_off(&mut power);
        // The pin stays an output, low, for the rest of the run (a dropped driver would let it
        // float).
        std::mem::forget(power);
        log::info!("ethernet: stopped and freed, PHY off");
    }

    /// The link's speed in Mbit/s, once up.
    pub fn speed_mbps(&self) -> Option<u32> {
        self.speed.map(Speed::mbps)
    }

    fn ms(&self, now: Instant) -> u64 {
        u64::try_from(now.saturating_duration_since(self.boot).as_millis()).unwrap_or(u64::MAX)
    }

    /// When the watch has something to say next.
    pub fn next_at(&self) -> Option<Instant> {
        let at = self.watch.as_ref()?.next_at()?;
        Some(self.boot + Duration::from_millis(at))
    }

    /// One turn of the serving loop: the link's event, logged and given to the watch; then what
    /// the watch asks for at `now`.
    pub fn turn(&mut self, event: Option<&Event>, now: Instant) -> (Change, EthernetStep) {
        let ms = self.ms(now);
        let change = match event {
            Some(Event::EthUp) => {
                let (speed, duplex) = speed_duplex(&self.eth);
                self.speed = speed;
                log::info!("{}", link_up_line(speed, duplex));
                if let Some(watch) = &mut self.watch {
                    watch.link(true, ms);
                }
                Change::Same
            }
            Some(Event::EthDown) => {
                log::warn!("{LINK_DOWN_LINE}");
                // No speed while the link is down (the Resources card shows none).
                self.speed = None;
                if let Some(watch) = &mut self.watch {
                    watch.link(false, ms);
                }
                Change::Down
            }
            Some(Event::EthGotIp(address)) => {
                log::info!("{}", ethernet_address_line(*address));
                if let Some(watch) = &mut self.watch {
                    watch.address();
                }
                Change::Up(*address)
            }
            _ => Change::Same,
        };
        let step = self
            .watch
            .as_mut()
            .map_or(EthernetStep::Stay, |watch| watch.step(ms));
        (change, step)
    }
}

/// The link's speed and duplex, as the driver reports them.
fn speed_duplex(eth: &EspEth<'static, RmiiEth>) -> (Option<Speed>, Option<bool>) {
    let handle = eth.driver().handle();
    let mut speed: u32 = u32::MAX;
    let mut duplex: u32 = u32::MAX;
    // SAFETY: the handle is the live driver's; each command writes one 32-bit enum into the
    // variable it is given.
    let speed_read = esp!(unsafe {
        esp_eth_ioctl(
            handle,
            esp_eth_io_cmd_t_ETH_CMD_G_SPEED,
            (&mut speed as *mut u32).cast(),
        )
    })
    .is_ok();
    // SAFETY: as above.
    let duplex_read = esp!(unsafe {
        esp_eth_ioctl(
            handle,
            esp_eth_io_cmd_t_ETH_CMD_G_DUPLEX_MODE,
            (&mut duplex as *mut u32).cast(),
        )
    })
    .is_ok();
    // ESP-IDF's enums: ETH_SPEED_10M 0, ETH_SPEED_100M 1; ETH_DUPLEX_HALF 0, ETH_DUPLEX_FULL 1.
    let speed = match (speed_read, speed) {
        (true, 0) => Some(Speed::Mbps10),
        (true, 1) => Some(Speed::Mbps100),
        _ => None,
    };
    let duplex = match (duplex_read, duplex) {
        (true, 0) => Some(false),
        (true, 1) => Some(true),
        _ => None,
    };
    (speed, duplex)
}
