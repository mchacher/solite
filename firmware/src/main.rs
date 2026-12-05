//! Solite on the ESP32: starts ESP-IDF, writes its banner and its free memory to the serial log,
//! mounts its data partition and reads its network setting. The image of the box starts no radio
//! and no link; the image QEMU runs (feature `sim`) runs the engine on the simulated radio; the
//! radio image (feature `radio`) drives the EFR32 over the UART and runs the engine on it, joins
//! the Wi-Fi network of `/data/wifi.json`, sets its clock by SNTP, serves Sowel's API, `/ws` and
//! the interface on port 80, and takes the Wi-Fi settings on its serial console (spec 023).

mod app_desc;
mod backup_files;
#[cfg(feature = "radio")]
mod captive_dns;
#[cfg(feature = "radio")]
mod console;
#[cfg(feature = "radio")]
mod fetch;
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
#[cfg(feature = "radio")]
mod saver_thread;
#[cfg(feature = "scripts")]
mod script_alloc;
#[cfg(feature = "scripts")]
mod scripts;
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
/// (spec 023 R1.1, R1.3).
#[cfg(feature = "radio")]
fn wifi_settings() -> Option<solite_core::network::WifiSettings> {
    use solite_core::network::{loaded_line, no_settings_line, refused_line, wifi_settings};
    let text = match storage::FatStorage::new().read(console::WIFI_FILE) {
        Ok(Some(text)) => text,
        Ok(None) => {
            log::warn!("{}", no_settings_line());
            return None;
        }
        Err(e) => {
            log::warn!("{e}, no link started");
            return None;
        }
    };
    match wifi_settings(&text) {
        Ok(settings) => {
            log::info!("{}", loaded_line(&settings));
            Some(settings)
        }
        Err(refusal) => {
            log::warn!("{}", refused_line(refusal));
            None
        }
    }
}

/// The radio image after the storage: the link chosen, the interface's marker, the console, the
/// Wi-Fi station, the engine; then `main` runs the link's loop (with Wi-Fi) or waits for the
/// engine (without).
#[cfg(feature = "radio")]
fn run_radio() {
    use solite_core::network::{Link, boot_lines_radio, choose, parse};
    use solite_core::supervisor::Mode;
    use std::sync::atomic::Ordering;

    // The supervisor first (spec 036): why the box restarted, and whether the engine runs at all.
    let mode = supervisor::boot();
    let text = network_setting();
    // No cable detection in this image: `auto` means Wi-Fi (Ethernet is E3e).
    for line in boot_lines_radio(text.as_deref(), false) {
        log::info!("{line}");
    }
    log::info!("{}", ui_files::UI_MARKER);
    if let Err(e) = console::start() {
        log::error!("{e}");
    }
    // The updates: the key line, the OTA thread; without it, the update route answers 503.
    if let Err(e) = ota::start() {
        log::error!("{e}");
    }
    let link = choose(parse(text.as_deref()).0, false);
    let settings = match link {
        Link::Wifi => wifi_settings(),
        Link::Ethernet => None,
    };
    // The setup hotspot (spec 101): decided once, from the choice, the settings and the boot.
    let opening = solite_core::portal::opening(
        link,
        settings.is_some(),
        radio_engine::reset_reason() == solite_core::radio::serial::ResetReason::PowerOn,
    );
    if let solite_core::portal::Opening::Never(reason) = opening
        && let Some(line) = solite_core::portal::never_line(reason, settings.is_some())
    {
        log::warn!("{line}");
    }
    let wifi_wanted = settings.is_some()
        || (link == Link::Wifi && !matches!(opening, solite_core::portal::Opening::Never(_)));
    let (sender, events) = std::sync::mpsc::channel();
    let station = wifi_wanted
        .then(|| {
            let modem = match esp_idf_svc::hal::peripherals::Peripherals::take() {
                Ok(peripherals) => peripherals.modem,
                Err(e) => {
                    log::error!("wifi: {e}, no link started");
                    return None;
                }
            };
            match wifi::start(modem, settings.as_ref(), opening, &sender) {
                Ok(station) => Some(station),
                Err(e) => {
                    log::error!("{e}, no link started");
                    None
                }
            }
        })
        .flatten();
    if settings.is_none() || station.is_none() {
        // Nothing to wait for: the saves are never held without a network to join (a box with the
        // hotspot only has the clock once a phone's choice is joined).
        wifi::CLOCK_SET.store(true, Ordering::SeqCst);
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
        let _ = sender.send(wifi::Event::Home(radio_engine::Shared { home, hub }));
        drop(sender);
        // Neither arm returns: `wifi::run` serves for good, the idle loop waits for the restart.
        match station {
            Some(station) => wifi::run(station, &events),
            // Without Wi-Fi there is nothing to serve: the box idles until its retry restart.
            None => loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
            },
        }
    }
    let handle = match radio_engine::spawn(station.is_some().then(|| sender.clone())) {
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
    if let Some(station) = station {
        wifi::run(station, &events);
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
    use solite_core::engine::load_home;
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
                match load_home(&storage::FatStorage::new(), wall) {
                    Ok(home) => home,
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
