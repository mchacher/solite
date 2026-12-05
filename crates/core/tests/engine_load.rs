//! The engine's load meter (spec 080): the four maxima recorded by `engine::run_metered` on the
//! simulated radio, with the storage in memory and a fake clock. And the loop's saves as a
//! parameter (spec 083): a loop that writes nothing, and a `Saver` ticked from another thread, as
//! the box's `saver` thread does.

mod mem_storage;
mod support;
mod sync_storage;

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mem_storage::MemStorage;
use solite_core::devices::lock;
use solite_core::engine::{
    self, Clocks, DEFINITION_DELAY_MS, DEVICE_VALUES_FILE, LoadMeter, LoadSnapshot, LoopSaves,
    NoRecipes, RETRY_MS, Saver, Storage, ZONES_FILE,
};
use solite_core::home::Home;
use solite_core::radio::{NetworkSettings, Radio, RadioTransport, TransportError};
use solite_sim::{DeviceReport, FakeClock, Kind, Ncp, SimDevice, SimTransport};
use support::{Rig, T0, eui};
use sync_storage::SyncStorage;

/// A hang is a failure: every wait of these tests ends after this.
const GUARD: Duration = Duration::from_secs(10);

/// What runs after every read of the engine, given the count of reads.
type AfterRead = Rc<RefCell<Box<dyn FnMut(usize)>>>;

/// The simulated radio; `after_read` runs after every read (it may stop the loop, or fail the
/// radio through `fail_from`).
struct Probe {
    inner: SimTransport<FakeClock>,
    time: Rc<Cell<u64>>,
    mirror: Arc<AtomicU64>,
    reads: Rc<Cell<usize>>,
    after_read: AfterRead,
    /// Every read from this one on fails (0: never).
    fail_from: Rc<Cell<usize>>,
}

impl RadioTransport for Probe {
    fn read(&mut self, buf: &mut [u8], timeout_ms: u64) -> Result<usize, TransportError> {
        let n = self.inner.read(buf, timeout_ms)?;
        self.mirror.store(self.time.get(), Ordering::SeqCst);
        self.reads.set(self.reads.get() + 1);
        let count = self.reads.get();
        if self.fail_from.get() != 0 && count >= self.fail_from.get() {
            return Err(TransportError::Io("uart read failed".into()));
        }
        (self.after_read.borrow_mut())(count);
        Ok(n)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), TransportError> {
        self.inner.write(bytes)
    }
}

type Wired = Radio<Probe, Box<dyn FnMut() -> u64>>;

struct Bench {
    radio: Wired,
    ncp: Rc<RefCell<Ncp>>,
    stop: Arc<AtomicBool>,
    mirror: Arc<AtomicU64>,
    after_read: AfterRead,
    fail_from: Rc<Cell<usize>>,
}

fn scripted() -> impl FnMut(&mut [u8]) -> Result<(), String> {
    let mut n = 0u8;
    move |buffer: &mut [u8]| {
        n = n.wrapping_add(1);
        buffer.fill(n);
        buffer[0] = 1;
        Ok(())
    }
}

/// A temperature sensor, paired and reporting, on a radio that listens.
fn bench() -> Bench {
    let mut wire = eui(0x20);
    wire.reverse();
    let mut device = SimDevice::of_kind(Kind::TemperatureHumidity, wire, None, None);
    device.nwk = 0x2000;
    device.auto_join = true;
    let mut ncp = Ncp::recording();
    ncp.devices = vec![device];
    let ncp = Rc::new(RefCell::new(ncp));
    let clock = FakeClock::default();
    let time = Rc::clone(&clock.time);
    let stop = Arc::new(AtomicBool::new(false));
    let mirror = Arc::new(AtomicU64::new(0));
    let after_read: AfterRead = Rc::new(RefCell::new(Box::new(|_| {})));
    let fail_from = Rc::new(Cell::new(0));
    let transport = Probe {
        inner: SimTransport::new(Rc::clone(&ncp), Vec::new(), 1, clock),
        time: Rc::clone(&time),
        mirror: Arc::clone(&mirror),
        reads: Rc::new(Cell::new(0)),
        after_read: Rc::clone(&after_read),
        fail_from: Rc::clone(&fail_from),
    };
    let reads = Rc::clone(&transport.reads);
    let mut radio: Wired = Radio::new(transport, Box::new(move || time.get()));
    radio.identify().unwrap();
    radio
        .start_network(
            &NetworkSettings::default(),
            None,
            false,
            &mut scripted(),
            &mut |_| Ok(()),
        )
        .unwrap();
    radio.permit_join(180).unwrap();
    let mut polls = 0;
    while polls < 2000 {
        radio.poll_pairing().unwrap();
        polls += 1;
        if polls > 50 && !radio.pairing_busy() {
            break;
        }
    }
    radio.close_joining().unwrap();
    // The reads of the pairing are not the engine's: the count starts again.
    reads.set(0);
    ncp.borrow_mut().device_report(
        0,
        &DeviceReport {
            temperature: Some(21.5),
            humidity: Some(48.0),
            ..DeviceReport::default()
        },
    );
    Bench {
        radio,
        ncp,
        stop,
        mirror,
        after_read,
        fail_from,
    }
}

impl Bench {
    /// Stops the loop after this many reads of the engine.
    fn stop_after(&self, reads: usize) {
        let stop = Arc::clone(&self.stop);
        *self.after_read.borrow_mut() = Box::new(move |count| {
            if count >= reads {
                stop.store(true, Ordering::SeqCst);
            }
        });
    }

    fn clocks(&self) -> Clocks {
        let mirror = Arc::clone(&self.mirror);
        let again = Arc::clone(&self.mirror);
        Clocks {
            now: Arc::new(move || T0 + mirror.load(Ordering::SeqCst)),
            monotonic: Arc::new(move || again.load(Ordering::SeqCst)),
        }
    }
}

fn home() -> Mutex<Home> {
    let mut rig = Rig::new();
    let zone = rig.zone("Cellar");
    let sensor = rig.sensor(0x20);
    rig.equipment("Cellar climate", "sensor", &zone, &[&sensor]);
    Mutex::new(rig.home)
}

fn run<S: Storage>(
    bench: &mut Bench,
    home: &Mutex<Home>,
    storage: S,
    load: &LoadMeter,
) -> Result<bool, String> {
    let mut saver = Saver::new(storage, T0);
    let clocks = bench.clocks();
    engine::run_metered(
        &mut bench.radio,
        home,
        &mut saver,
        &mut NoRecipes,
        &clocks,
        &bench.stop,
        &mut scripted(),
        false,
        &mut |_| {},
        load,
    )
    .map_err(String::from)
}

/// A storage whose every write takes `delay`.
struct Slow<'a> {
    inner: &'a MemStorage,
    delay: Duration,
}

impl Storage for Slow<'_> {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        (&self.inner).read(name)
    }

    fn write(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> io::Result<Option<String>>,
    ) -> Result<(), String> {
        std::thread::sleep(self.delay);
        (&self.inner).write(name, next)
    }

    fn locate(&self, name: &str) -> String {
        (&self.inner).locate(name)
    }
}

fn snapshot_after_a_run(reads: usize) -> LoadSnapshot {
    let mut bench = bench();
    bench.stop_after(reads);
    let load = LoadMeter::new();
    let storage = MemStorage::default();
    assert!(run(&mut bench, &home(), &storage, &load).unwrap());
    load.snapshot()
}

#[test]
fn the_first_turn_of_a_call_records_no_stretch_away_from_the_radio() {
    // The loop stops after its first read: one turn, one poll, no second poll to close a stretch.
    let seen = snapshot_after_a_run(1);
    assert_eq!(seen.away_us, 0, "{seen:?}");
}

#[test]
fn a_run_with_measures_records_the_hold_and_the_stretch_away_from_the_radio() {
    let seen = snapshot_after_a_run(30);
    assert!(seen.lock_held_us > 0, "{seen:?}");
    assert!(seen.away_us > 0, "{seen:?}");
}

#[test]
fn a_slow_save_is_the_save_figure_and_part_of_the_stretch_away_from_the_radio() {
    let mut bench = bench();
    bench.stop_after(10);
    let load = LoadMeter::new();
    let mem = MemStorage::default();
    let storage = Slow {
        inner: &mem,
        delay: Duration::from_millis(20),
    };
    assert!(run(&mut bench, &home(), storage, &load).unwrap());
    assert!(
        mem.attempts.get() > 0,
        "the first turn saved the definitions"
    );
    let seen = load.snapshot();
    assert!(seen.save_us >= 20_000, "{seen:?}");
    assert!(seen.away_us >= seen.save_us, "{seen:?}");
}

#[test]
fn a_thread_holding_the_home_lock_is_the_lock_wait_figure() {
    let mut bench = bench();
    bench.stop_after(12);
    let home = home();
    let load = LoadMeter::new();
    let storage = MemStorage::default();
    let (go, go_in) = mpsc::channel::<()>();
    let (locked, locked_in) = mpsc::channel::<()>();
    let home_ref = &home;
    std::thread::scope(|scope| {
        let holder = scope.spawn(move || {
            // Waits for the engine's third read, takes the lock, tells it, holds it 20 ms.
            if go_in.recv_timeout(GUARD).is_err() {
                return;
            }
            let guard = home_ref.lock().unwrap();
            let _ = locked.send(());
            std::thread::sleep(Duration::from_millis(20));
            drop(guard);
        });
        let stop = Arc::clone(&bench.stop);
        *bench.after_read.borrow_mut() = Box::new(move |count| {
            if count == 3 {
                go.send(()).unwrap();
                locked_in
                    .recv_timeout(GUARD)
                    .expect("the thread holds the lock");
            }
            if count >= 12 {
                stop.store(true, Ordering::SeqCst);
            }
        });
        assert!(run(&mut bench, &home, &storage, &load).unwrap());
        holder.join().unwrap();
    });
    let seen = load.snapshot();
    assert!(seen.lock_wait_us >= 15_000, "{seen:?}");
}

#[test]
fn the_figures_recorded_before_a_radio_error_stay_readable() {
    let mut bench = bench();
    bench.fail_from.set(20);
    let load = LoadMeter::new();
    let storage = MemStorage::default();
    let error = run(&mut bench, &home(), &storage, &load).unwrap_err();
    assert!(error.starts_with("radio: "), "{error}");
    let seen = load.snapshot();
    assert!(seen.lock_held_us > 0, "{seen:?}");
    assert!(seen.away_us > 0, "{seen:?}");
    // Nothing else was sent to the radio after the error: the meter alone is what is read.
    assert!(bench.ncp.borrow().sent.len() < 10_000);
}

// ---- The loop's saves as a parameter (spec 083) ----

/// A `LoopSaves` that writes nothing, as the box's engine loop has: it counts its feeds and ticks,
/// and fails its tick number `fail_at` (1-based; 0: never).
#[derive(Default)]
struct NoSaves {
    feeds: usize,
    ticks: usize,
    fail_at: usize,
}

impl LoopSaves for NoSaves {
    fn feed(&mut self) {
        self.feeds += 1;
    }

    fn tick(&mut self, _home: &Mutex<Home>, _now: u64) -> Result<(), String> {
        self.ticks += 1;
        if self.ticks == self.fail_at {
            return Err("saves: refused".to_string());
        }
        Ok(())
    }
}

fn run_with(
    bench: &mut Bench,
    home: &Mutex<Home>,
    saves: &mut dyn LoopSaves,
    load: &LoadMeter,
) -> Result<bool, String> {
    let clocks = bench.clocks();
    engine::run_metered(
        &mut bench.radio,
        home,
        saves,
        &mut NoRecipes,
        &clocks,
        &bench.stop,
        &mut scripted(),
        false,
        &mut |_| {},
        load,
    )
    .map_err(String::from)
}

#[test]
fn a_loop_whose_saves_write_nothing_runs_its_turns_and_applies_the_measures() {
    let mut bench = bench();
    bench.stop_after(30);
    let home = home();
    let load = LoadMeter::new();
    let mut saves = NoSaves::default();
    assert!(run_with(&mut bench, &home, &mut saves, &load).unwrap());
    let seen = load.snapshot();
    assert!(saves.ticks >= 5, "{} turns", saves.ticks);
    assert!(seen.lock_held_us > 0 && seen.away_us > 0, "{seen:?}");
    // The reading of the sensor reached the home; the loop wrote nothing, so it is still unsaved.
    assert!(lock(&home).devices.changes().0, "the devices still unsaved");
    assert!(lock(&home).changes().0, "the zones still unsaved");
}

#[test]
fn the_loop_feeds_the_saves_once_per_turn() {
    let mut bench = bench();
    bench.stop_after(30);
    let mut saves = NoSaves::default();
    run_with(&mut bench, &home(), &mut saves, &LoadMeter::new()).unwrap();
    assert!(saves.ticks >= 5, "{} turns", saves.ticks);
    assert_eq!(saves.feeds, saves.ticks, "one feed and one tick per turn");
}

#[test]
fn the_error_of_a_saves_tick_ends_the_loop() {
    let mut bench = bench();
    let mut saves = NoSaves {
        fail_at: 3,
        ..NoSaves::default()
    };
    let error = run_with(&mut bench, &home(), &mut saves, &LoadMeter::new()).unwrap_err();
    assert_eq!(error, "saves: refused");
    assert_eq!(saves.ticks, 3, "no turn after the error");
}

#[test]
fn a_slow_save_on_another_thread_does_not_keep_the_loop_away_from_the_radio() {
    let mut bench = bench();
    let home = home();
    let storage = SyncStorage::default();
    storage.set_delay(Duration::from_millis(600));
    let (started, started_in) = mpsc::channel();
    storage.notify(started);
    let saver = Mutex::new(Saver::new(storage.clone(), T0));
    let load = LoadMeter::new();
    let (go, go_in) = mpsc::channel::<()>();
    let mut saves = NoSaves::default();
    std::thread::scope(|scope| {
        let (saver, home_ref) = (&saver, &home);
        let saver_thread = scope.spawn(move || {
            if go_in.recv_timeout(GUARD).is_ok() {
                lock(saver).tick(home_ref, T0, false).unwrap();
            }
        });
        let stop = Arc::clone(&bench.stop);
        *bench.after_read.borrow_mut() = Box::new(move |count| {
            if count == 3 {
                go.send(()).unwrap();
                started_in
                    .recv_timeout(GUARD)
                    .expect("the saver thread is in a write");
            }
            if count >= 40 {
                stop.store(true, Ordering::SeqCst);
            }
        });
        assert!(run_with(&mut bench, &home, &mut saves, &load).unwrap());
        assert_eq!(
            storage.finished(),
            0,
            "the loop ended while the write was in progress"
        );
        saver_thread.join().unwrap();
    });
    let seen = load.snapshot();
    assert!(seen.away_us < 300_000, "away from the radio: {seen:?}");
    assert!(storage.finished() >= 2, "the saver thread's writes ended");
}

/// Ticks `saver` at each of `times` and returns the writes attempted after each tick.
fn attempts_by_tick(
    saver: &Mutex<Saver<SyncStorage>>,
    home: &Mutex<Home>,
    storage: &SyncStorage,
    times: &[u64],
) -> Vec<usize> {
    times
        .iter()
        .map(|now| {
            lock(saver).tick(home, *now, false).unwrap();
            storage.attempts()
        })
        .collect()
}

#[test]
fn a_saver_ticked_from_another_thread_while_the_engine_runs_writes_at_the_same_moments() {
    let times = [
        T0 + 1_000,
        T0 + DEFINITION_DELAY_MS,
        T0 + 1_000 + DEFINITION_DELAY_MS - 1,
        T0 + 1_000 + DEFINITION_DELAY_MS,
        T0 + 2_000 + DEFINITION_DELAY_MS,
    ];
    let delayed = |storage: &SyncStorage| {
        Mutex::new(Saver::new(storage.clone(), T0).with_definition_delay(DEFINITION_DELAY_MS))
    };
    // In this thread, as the loop does it.
    let direct_storage = SyncStorage::default();
    let direct = attempts_by_tick(&delayed(&direct_storage), &home(), &direct_storage, &times);
    // On a second thread, while the engine's loop runs on this one.
    let storage = SyncStorage::default();
    let (saver, home) = (delayed(&storage), home());
    let mut bench = bench();
    bench.stop_after(30);
    let mut saves = NoSaves::default();
    let through_thread = std::thread::scope(|scope| {
        let (saver, home, storage) = (&saver, &home, &storage);
        let ticker = scope.spawn(move || attempts_by_tick(saver, home, storage, &times));
        assert!(run_with(&mut bench, home, &mut saves, &LoadMeter::new()).unwrap());
        ticker.join().unwrap()
    });
    assert_eq!(through_thread, direct);
    assert_eq!(direct[0], 0, "nothing at the first sight of a change");
    assert_eq!(direct[2], 0, "nothing one millisecond before the delay");
    assert!(direct[3] > 0, "written when the delay is over: {direct:?}");
    assert_eq!(storage.names(), direct_storage.names());
}

#[test]
fn a_failing_storage_ticked_from_another_thread_is_retried_at_its_retry_time_and_the_loop_runs() {
    let mut bench = bench();
    bench.stop_after(30);
    let storage = SyncStorage::default();
    storage.set_fail(true);
    let shown = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&shown);
    let saver = Mutex::new(
        Saver::new(storage.clone(), 0)
            .with_sink(move |message| lock(&sink).push(message.to_string())),
    );
    let home = home();
    let mut saves = NoSaves::default();
    std::thread::scope(|scope| {
        let (saver, home, storage) = (&saver, &home, &storage);
        let ticker = scope.spawn(move || {
            lock(saver).tick(home, 1_000, false).unwrap();
            let attempts = storage.attempts();
            assert!(attempts > 0, "the first tick tried");
            // Not before the retry delay.
            storage.set_fail(false);
            lock(saver).tick(home, 2_000, false).unwrap();
            assert_eq!(storage.attempts(), attempts);
            lock(saver).tick(home, 1_000 + RETRY_MS, false).unwrap();
        });
        assert!(run_with(&mut bench, home, &mut saves, &LoadMeter::new()).unwrap());
        ticker.join().unwrap();
    });
    assert!(lock(&shown).iter().any(|m| m.starts_with("zones: ")));
    assert!(storage.text(ZONES_FILE).unwrap().contains("Cellar"));
}

#[test]
fn a_change_made_while_the_saver_thread_is_in_a_file_is_written_by_the_forced_tick() {
    let home = home();
    let storage = SyncStorage::default();
    storage.set_delay(Duration::from_millis(50));
    let (started, started_in) = mpsc::channel();
    storage.notify(started);
    let saver = Mutex::new(Saver::new(storage.clone(), T0));
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (saver, home, stop) = (&saver, &home, &stop);
        // The box's `saver` thread: ticks until its stop flag is set.
        let thread = scope.spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                lock(saver).tick(home, T0, false).unwrap();
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        // The zones are written after the device files: a reading that changes now is not in the
        // tick's files, and is not due (10 minutes) for a tick that is not forced.
        loop {
            let name = started_in
                .recv_timeout(GUARD)
                .expect("the zones are written");
            if name == ZONES_FILE {
                break;
            }
        }
        lock(home).devices.mark_states_changed();
        stop.store(true, Ordering::SeqCst);
        thread.join().unwrap();
    });
    assert!(
        storage.text(ZONES_FILE).is_some(),
        "the file in progress ended"
    );
    assert!(storage.text(DEVICE_VALUES_FILE).is_none(), "not due yet");
    lock(&saver).tick(&home, T0, true).unwrap();
    assert!(
        storage.text(DEVICE_VALUES_FILE).is_some(),
        "the forced tick wrote it"
    );
}

#[test]
fn a_saver_is_send_so_a_thread_can_hold_it() {
    fn is_send<T: Send>() {}
    is_send::<Saver<SyncStorage>>();
}
