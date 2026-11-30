//! The engine's load meter (spec 080): the four maxima recorded by `engine::run_metered` on the
//! simulated radio, with the storage in memory and a fake clock.

mod mem_storage;
mod support;

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mem_storage::MemStorage;
use solite_core::engine::{self, Clocks, LoadMeter, LoadSnapshot, Saver, Storage};
use solite_core::home::Home;
use solite_core::radio::{NetworkSettings, Radio, RadioTransport, TransportError};
use solite_sim::{DeviceReport, FakeClock, Kind, Ncp, SimDevice, SimTransport};
use support::{Rig, T0, eui};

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
