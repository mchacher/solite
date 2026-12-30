//! Solite on the ESP32: starts ESP-IDF, writes its banner and its free memory to the serial log,
//! mounts its data partition and reads its network setting. The image of the box starts no radio
//! and no link; the image QEMU runs (feature `sim`) runs the engine on the simulated radio; the
//! radio image (feature `radio`) drives the EFR32 over the UART and runs the engine on it, runs on
//! Ethernet when a cable is there (spec 109) or joins the Wi-Fi network of `/data/wifi.json`, sets
//! its clock by SNTP, serves Sowel's API, `/ws` and the interface on port 80, and takes the Wi-Fi
//! settings on its serial console (spec 023).

mod app_desc;
mod backup_files;
#[cfg(feature = "radio")]
mod captive_dns;
#[cfg(feature = "radio")]
mod console;
#[cfg(feature = "radio")]
mod ethernet;
#[cfg(feature = "radio")]
mod fetch;
#[cfg(any(feature = "radio", feature = "sim"))]
mod flags;
#[cfg(feature = "sim")]
mod flags_check;
#[cfg(feature = "radio")]
mod health;
#[cfg(feature = "radio")]
mod http_server;
#[cfg(feature = "sim")]
mod impacts_check;
#[cfg(any(feature = "radio", feature = "sim", feature = "power-cut-probe"))]
mod job_thread;
#[cfg(feature = "radio")]
mod live_ws;
#[cfg(feature = "radio")]
mod liveness;
#[cfg(feature = "radio")]
mod mdns;
#[cfg(feature = "sim")]
mod measure;
mod memory;
#[cfg(feature = "radio")]
mod ota;
#[cfg(feature = "radio")]
mod radio_engine;
#[cfg(feature = "radio")]
mod radio_uart;
mod ring_file;
#[cfg(feature = "radio")]
mod saver_thread;
#[cfg(feature = "scripts")]
mod script_alloc;
#[cfg(feature = "scripts")]
mod scripts;
#[cfg(feature = "radio")]
mod serving;
#[cfg(feature = "sim")]
mod simulated;
mod slot_files;
mod storage;
#[cfg(feature = "radio")]
mod supervisor;
#[cfg(feature = "sim")]
mod update_check;
#[cfg(feature = "radio")]
mod wifi;

/// The interface packed by `build.rs` (spec 022's `crates/ui-embed`): gzip files in the flash.
#[cfg(feature = "radio")]
mod ui_files {
    include!(concat!(env!("OUT_DIR"), "/ui_files.rs"));
}

#[cfg(all(feature = "radio", feature = "sim"))]
compile_error!("radio and sim are two images");

// The measuring image carries no QuickJS (spec 041 R6.2): its numbers are the engine's alone.
#[cfg(all(feature = "flash-saves", feature = "scripts"))]
compile_error!("the measuring image (flash-saves) is built without scripts");

use solite_core::engine::Storage;
use solite_core::storage_mount::{KEPT_REPEAT, MountOutcome, kept_line, way_out_line};

/// The network setting's file, in the data partition.
const NETWORK_FILE: &str = "network.json";

/// Mounts the data partition, logs it and finishes a pending restore. Without it, nothing else
/// can run. `Ok(false)` is a partition that does not mount and holds data (spec 087): kept as it
/// is, the caller starts nothing.
fn mount_storage() -> Result<bool, String> {
    match storage::mount()? {
        MountOutcome::Mounted => {}
        MountOutcome::Formatted(reason) => log::info!("storage: formatted ({reason})"),
        MountOutcome::Kept { reason, offset } => {
            log::error!("{}", kept_line(storage::BASE, &reason, offset));
            return Ok(false);
        }
    }
    let (used, total) = storage::usage()?;
    log::info!(
        "storage: {}, {} KB used of {} KB",
        storage::BASE,
        used / 1024,
        total / 1024
    );
    // A restore the last run left is finished first (spec 035, R6): before the network setting,
    // the console, the Wi-Fi and the engine read the partition.
    backup_files::apply_pending();
    // The probe's last run and what `/data` holds (spec 089 R4.2), before anything else reads it.
    slot_files::probe_report();
    // The image of the QEMU power-cut run (R4.3): the probe starts 5 s after the storage line.
    #[cfg(feature = "power-cut-probe")]
    if let Err(e) = slot_files::probe_after_boot() {
        log::error!("{e}");
    }
    Ok(true)
}

/// The kept state (spec 087): nothing else runs, the way out is logged every minute, for ever
/// (the first time one minute after the cannot-mount line). The main task is not subscribed to
/// the task watchdog.
fn wait_kept() -> ! {
    loop {
        std::thread::sleep(KEPT_REPEAT);
        log::error!("{}", way_out_line());
    }
}

/// The network setting's text, or `None` (a read error is logged).
fn network_setting() -> Option<String> {
    match storage::FatStorage::new().read(NETWORK_FILE) {
        Ok(text) => text,
        Err(e) => {
            log::warn!("{e}");
            None
        }
    }
}

/// Reads the network setting and logs the choice, for the images without a link: no link is
/// started (the radio image's path starts Wi-Fi, `run_radio`).
#[cfg(not(feature = "radio"))]
fn log_network() {
    // No cable detection: the choice is made as if none is plugged.
    for line in solite_core::network::boot_lines(network_setting().as_deref(), false) {
        log::info!("{line}");
    }
}

#[cfg(feature = "sim")]
fn run_engine() {
    update_check::run();
    impacts_check::run();
    flags_check::run();
    if let Err(e) = simulated::seed() {
        log::error!("{e}");
        return;
    }
    let before = measure::free_total();
    measure::start_local_minimum();
    let spawned = std::thread::Builder::new()
        .name("engine".into())
        .stack_size(simulated::STACK_BYTES)
        .spawn(move || simulated::run(before));
    let result = match spawned {
        // The target's panic strategy is abort (spec 036 R7): a panic restarts the chip, so `join`
        // never returns the error of a panicked thread; the branch is kept for the type.
        Ok(handle) => handle
            .join()
            .map_err(|_| "engine: the thread panicked".to_string()),
        Err(e) => Err(format!("engine: cannot start its thread: {e}")),
    };
    match result {
        // The engine's line is logged by the run itself, before the script phase's (spec 041 R6.2).
        Ok(Ok(())) => {}
        Ok(Err(e)) | Err(e) => log::error!("{e}"),
    }
    measure::stop_local_minimum();
}

/// The Wi-Fi settings to start the station with, or `None` with the line that says why not
/// (spec 023 R1.1, R1.3). Before the link is chosen and on Ethernet (`lines` false) they are only
/// looked at, for the cable's rules (spec 109), and nothing is logged.
#[cfg(feature = "radio")]
fn wifi_settings(lines: bool) -> Option<solite_core::network::WifiSettings> {
    use solite_core::network::{loaded_line, no_settings_line, refused_line, wifi_settings};
    let text = match storage::FatStorage::new().read(console::WIFI_FILE) {
        Ok(Some(text)) => text,
        Ok(None) => {
            if lines {
                log::warn!("{}", no_settings_line());
            }
            return None;
        }
        Err(e) => {
            if lines {
                log::warn!("{e}, no link started");
            }
            return None;
        }
    };
    match wifi_settings(&text) {
        Ok(settings) => {
            if lines {
                log::info!("{}", loaded_line(&settings));
            }
            Some(settings)
        }
        Err(refusal) => {
            if lines {
                log::warn!("{}", refused_line(refusal));
            }
            None
        }
    }
}

/// The radio image after the storage: the cable test and the link chosen (spec 109), the
/// interface's marker, the console, the link started, the engine; then `main` runs the serving
/// loop on the link (or waits for the engine when no link could start).
#[cfg(feature = "radio")]
fn run_radio() {
    use esp_idf_svc::eventloop::EspSystemEventLoop;
    use esp_idf_svc::hal::peripherals::Peripherals;
    use solite_core::network::{
        Cable, CableTest, EthernetWatch, Link, WifiWatch, boot_lines_radio, cable_only, cable_test,
        choose, clock_set_at_once, parse,
    };
    use solite_core::portal::{self, Opening, Portal};
    use solite_core::radio::serial::ResetReason;
    use solite_core::supervisor::Mode;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};

    // The supervisor first (spec 036): why the box restarted, and whether the engine runs at all.
    let mode = supervisor::boot();
    let boot = std::time::Instant::now();
    let text = network_setting();
    let setting = parse(text.as_deref()).0;
    // Read before the link is chosen: a box with an account and no `wifi.json` has only its cable,
    // and never leaves it (its router may start long after it).
    let installed = solite_core::engine::home_installed(&storage::FatStorage::new());
    let only_cable = cable_only(
        setting,
        installed,
        &storage::FatStorage::new().read(console::WIFI_FILE),
    );
    // The peripherals and the system event loop, taken once and handed to the links.
    let peripherals = match Peripherals::take() {
        Ok(peripherals) => Some(peripherals),
        Err(e) => {
            log::error!("network: {e}, no link started");
            None
        }
    };
    let sysloop = match EspSystemEventLoop::take() {
        Ok(sysloop) => Some(sysloop),
        Err(e) => {
            log::error!("network: {e}, no link started");
            None
        }
    };
    let name = serving::box_name().unwrap_or_else(|e| {
        log::error!("{e}");
        "solite-000000"
    });
    let (modem, hardware) = match peripherals {
        Some(p) => {
            let pins = p.pins;
            let hardware = ethernet::Hardware {
                mac: p.mac,
                power: pins.gpio5,
                clock: pins.gpio0,
                mdc: pins.gpio23,
                mdio: pins.gpio18,
                rxd0: pins.gpio25,
                rxd1: pins.gpio26,
                crs_dv: pins.gpio27,
                txd0: pins.gpio19,
                txd1: pins.gpio22,
                tx_en: pins.gpio21,
            };
            (Some(p.modem), Some(hardware))
        }
        None => (None, None),
    };
    let (sender, events) = std::sync::mpsc::channel();
    // The TCP/IP stack first: the SNTP setting below posts to its task (it aborted without it).
    match serving::init_stack() {
        Ok(()) => serving::ntp_from_dhcp(),
        Err(e) => log::error!("{e}"),
    }
    // The cable test (spec 109 R1): `auto` waits for the link, `ethernet` (and `auto` with only the
    // cable) starts it, `wifi` (and `auto` after a lost-cable restart) never powers the PHY. The
    // safe mode keeps it.
    let test = cable_test(setting, supervisor::cable_lost_earlier(), only_cable);
    let mut wired = None;
    // A boot that does not use the Ethernet drives GPIO5 low (the PHY off) for the run;
    // `ethernet::start` does it itself on any error.
    let unused = |test: CableTest, hardware: Option<ethernet::Hardware>| {
        if let Some(hardware) = hardware {
            ethernet::keep_off(hardware.power);
        }
        match test {
            CableTest::Off if setting == solite_core::network::NetworkSetting::Auto => {
                Cable::LostEarlier
            }
            CableTest::Wait => Cable::Absent,
            _ => Cable::Untested,
        }
    };
    let cable = match (test, hardware, &sysloop) {
        (CableTest::Off, hardware, _) | (_, hardware, None) => unused(test, hardware),
        (test, Some(hardware), Some(sysloop)) => {
            match ethernet::start(hardware, sysloop, name, &sender, boot) {
                Ok(eth) => {
                    let cable = match test {
                        CableTest::Wait if eth.wait_link() => Cable::Present,
                        CableTest::Wait => Cable::Absent,
                        _ if only_cable => Cable::Only,
                        _ => Cable::Untested,
                    };
                    wired = Some(eth);
                    cable
                }
                Err(e) => {
                    log::error!("{e}");
                    if test == CableTest::Wait {
                        Cable::Absent
                    } else {
                        Cable::Untested
                    }
                }
            }
        }
        (test, None, _) => unused(test, None),
    };
    for line in boot_lines_radio(text.as_deref(), cable) {
        log::info!("{line}");
    }
    let link = choose(setting, cable.present());
    // Wi-Fi chosen: the Ethernet is stopped and freed, its PHY powered off, before the Wi-Fi
    // starts; the two links never run together.
    if link == Link::Wifi
        && let Some(eth) = wired.take()
    {
        eth.stop();
    }
    log::info!("{}", ui_files::UI_MARKER);
    if let Err(e) = console::start() {
        log::error!("{e}");
    }
    // The updates: the key line, the OTA thread; without it, the update route answers 503.
    if let Err(e) = ota::start() {
        log::error!("{e}");
    }
    let settings = wifi_settings(link == Link::Wifi);
    let power_on = radio_engine::reset_reason() == ResetReason::PowerOn;
    // The setup hotspot (spec 101): decided once, from the choice, the settings and the boot.
    let opening = portal::opening(link, settings.is_some(), power_on);
    if let Opening::Never(reason) = opening
        && let Some(line) = portal::never_line(reason, settings.is_some())
    {
        log::warn!("{line}");
    }
    let base = serving::Base {
        name,
        portal: Arc::new(Mutex::new(Portal::new(name, opening, 0))),
        boot,
        wifi_watch: WifiWatch::new(setting, supervisor::cable_retry_wait(), 0),
    };
    let mut later = None;
    let active = match link {
        Link::Ethernet => match (wired, modem, &sysloop) {
            (Some(mut eth), modem, sysloop) => {
                // No radio of the ESP32 feeds the generator in an Ethernet boot (D138).
                radio_engine::keep_entropy();
                let since_boot = u64::try_from(boot.elapsed().as_millis()).unwrap_or(u64::MAX);
                eth.arm(EthernetWatch::new(
                    setting,
                    settings.is_some(),
                    only_cable,
                    power_on,
                    since_boot,
                ));
                if let (Some(modem), Some(sysloop)) = (modem, sysloop) {
                    later = Some(serving::WifiLater {
                        modem,
                        sysloop: sysloop.clone(),
                        sender: sender.clone(),
                    });
                }
                serving::Active::Ethernet(Box::new(eth))
            }
            (None, _, _) => serving::Active::Idle,
        },
        Link::Wifi => {
            let wanted = settings.is_some() || !matches!(opening, Opening::Never(_));
            match (wanted, modem, &sysloop) {
                (true, Some(modem), Some(sysloop)) => {
                    let start = wifi::Start {
                        name,
                        portal: Arc::clone(&base.portal),
                        settings: settings.clone(),
                        opening,
                        origin: std::time::Instant::now(),
                    };
                    match wifi::start(modem, sysloop, start, &sender) {
                        Ok(station) => serving::Active::Wifi(Box::new(wifi::Wifi::new(station))),
                        Err(e) => {
                            log::error!("{e}, no link started");
                            serving::Active::Idle
                        }
                    }
                }
                _ => serving::Active::Idle,
            }
        }
    };
    let started = !matches!(active, serving::Active::Idle);
    if clock_set_at_once(link, settings.is_some(), started) {
        // Nothing to wait for: the saves are never held without a network to join (a box with the
        // hotspot only has the clock once a phone's choice is joined).
        serving::CLOCK_SET.store(true, Ordering::SeqCst);
    }
    if mode != Mode::Normal {
        // Safe mode: no engine thread, no radio. The API serves the saved home, refuses the
        // changes (the core's gate) and shows the supervisor's status.
        radio_engine::STOPPED.store(true, Ordering::SeqCst);
        let Some(home) = safe_home(mode == Mode::SafeBare) else {
            // No home to serve: the box idles until the safe mode's retry restarts it.
            loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        };
        let hub = solite_core::devices::lock(&home).live();
        let _ = sender.send(serving::Event::Home(radio_engine::Shared { home, hub }));
        drop(sender);
        if started {
            // The serving loop serves for good, on either link.
            serving::run(active, later, base, &events);
        }
        // Without a link there is nothing to serve: the box idles until its retry restart.
        loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    }
    let handle = match radio_engine::spawn(started.then(|| sender.clone())) {
        Ok(handle) => handle,
        Err(e) => {
            // Never idle (spec 036 R2): no engine thread is an engine error, the box restarts.
            let detail = format!("engine: cannot start its thread: {e}");
            log::error!("{detail}");
            supervisor::last_rung_restart(
                solite_core::supervisor::Reason::EngineError,
                &detail,
                &mut || Ok(()),
            );
            return;
        }
    };
    drop(sender);
    if started {
        serving::run(active, later, base, &events);
    }
    // The target's panic strategy is abort (spec 036 R7): a panic restarts the chip, `join` never
    // returns the error of a panicked thread; the branch is kept for the type.
    if handle.join().is_err() {
        log::error!("engine: the thread panicked");
    }
}

/// The home the safe mode serves: the saved one (safe), or an empty one (bare safe mode, or a
/// home that cannot be read: the error is logged). Presence is set as the engine does; no recipe
/// starts and no radio is driven.
#[cfg(feature = "radio")]
fn safe_home(bare: bool) -> Option<std::sync::Arc<std::sync::Mutex<solite_core::home::Home>>> {
    use solite_core::auth::BootPresence;
    use solite_core::engine::load_home_as;
    use solite_core::home::Home;
    use solite_core::radio::serial::ResetReason;
    use std::sync::{Arc, Mutex};

    // The home is built where the engine thread builds it in normal mode: on a stack of its size
    // in internal RAM (it reads the flash, D59), never on the main task's 8 KB, which a `Home`
    // overflows (the safe mode's crash loop of 2026-11-30). The thread ends with the build.
    let built = job_thread::run(
        c"safe-home",
        radio_engine::STACK_BYTES,
        job_thread::StackPlace::Internal,
        move || {
            let started = std::time::Instant::now();
            let mono = move || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let wall = radio_engine::wall_ms();
            let mut home = if bare {
                Home::new(wall)
            } else {
                match load_home_as(&storage::FatStorage::new(), wall, ota::damaged()) {
                    Ok(mut home) => {
                        solite_core::flags::check_home(
                            &storage::FatStorage::new(),
                            &mut home,
                            flags::flags(),
                        );
                        home
                    }
                    Err(e) => {
                        log::error!(
                            "safe mode: the home cannot be read ({e}), serving an empty one"
                        );
                        Home::new(wall)
                    }
                }
            };
            home.orders().set_clock(Arc::new(mono));
            home.set_presence(BootPresence::new(
                radio_engine::reset_reason() == ResetReason::PowerOn,
                Arc::new(mono),
            ));
            supervisor::set_supervision(&mut home);
            ota::share_status(&mut home);
            // The installed script recipes are shown refused (`Safe mode: not loaded`), and the
            // uninstall stays the way out of one that breaks the engine (spec 042 R3.8).
            scripts::load_installed(&mut home);
            // The history's directory, read once here (there is no saver in the safe mode): the
            // three history routes serve what `history.ring` holds (spec 116 R3). This thread's
            // stack is internal, as every flash call needs (D59).
            if !bare {
                home.history_read_directory(&storage::FatStorage::new());
            }
            Arc::new(Mutex::new(home))
        },
    );
    let home = match built {
        Ok(Some(home)) => home,
        Ok(None) => {
            log::error!("safe mode: the home's build ended on a panic");
            return None;
        }
        Err(e) => {
            log::error!("safe mode: cannot build the home: {e}");
            return None;
        }
    };
    supervisor::watch_home(&home);
    Some(home)
}

#[cfg(not(any(feature = "sim", feature = "radio")))]
fn run_engine() {
    log::info!("radio: none");
}

fn main() {
    // Links the ESP-IDF runtime patches; must be the first call.
    esp_idf_svc::sys::link_patches();
    // The log level stays ESP-IDF's default, info: no target is lowered. esp-idf-svc logs the
    // Wi-Fi configuration, password included, at debug level (target `esp_idf_svc::wifi`), so that
    // target must never go below info (spec 023 R1.6).
    esp_idf_svc::log::EspLogger::initialize_default();

    log::info!("{}", solite_core::banner());
    log::info!("{}", solite_core::memory_line(&memory::read()));
    match mount_storage() {
        Ok(false) => wait_kept(),
        #[cfg(not(feature = "radio"))]
        Ok(true) => {
            log_network();
            run_engine();
        }
        #[cfg(feature = "radio")]
        Ok(true) => run_radio(),
        Err(e) => log::error!("{e}"),
    }
    // The probe's thread runs on: the main task stays (the image of the power-cut run only).
    #[cfg(feature = "power-cut-probe")]
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}
