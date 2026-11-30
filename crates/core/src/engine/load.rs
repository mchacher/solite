//! The engine's load meter (spec 080): four maxima since boot, in microseconds, kept in atomics
//! so that any thread can read them while the engine records (32 bits: the ESP32's Xtensa core has
//! no 64-bit atomics; a `u32` of microseconds holds 71 minutes, and a longer time saturates).
//! Printed as the `load:` line beside
//! the box's `heap:` line.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// The four longest times the engine's loop saw, since the meter was made. Fixed memory: four
/// `AtomicU32` (16 bytes), nothing grows.
#[derive(Debug, Default)]
pub struct LoadMeter {
    lock_wait: AtomicU32,
    lock_held: AtomicU32,
    away: AtomicU32,
    save: AtomicU32,
}

/// A copy of the four maxima, in microseconds, for printing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoadSnapshot {
    pub lock_wait_us: u64,
    pub lock_held_us: u64,
    pub away_us: u64,
    pub save_us: u64,
}

/// A duration in microseconds, saturating at `u32::MAX` (71 minutes).
fn micros(d: Duration) -> u32 {
    u32::try_from(d.as_micros()).unwrap_or(u32::MAX)
}

impl LoadMeter {
    pub const fn new() -> Self {
        LoadMeter {
            lock_wait: AtomicU32::new(0),
            lock_held: AtomicU32::new(0),
            away: AtomicU32::new(0),
            save: AtomicU32::new(0),
        }
    }

    /// The wait to take the home lock.
    pub fn record_lock_wait(&self, d: Duration) {
        self.lock_wait.fetch_max(micros(d), Ordering::Relaxed);
    }

    /// The time the home lock was held.
    pub fn record_lock_held(&self, d: Duration) {
        self.lock_held.fetch_max(micros(d), Ordering::Relaxed);
    }

    /// A stretch of the loop away from the radio.
    pub fn record_away(&self, d: Duration) {
        self.away.fetch_max(micros(d), Ordering::Relaxed);
    }

    /// One `saver.tick`.
    pub fn record_save(&self, d: Duration) {
        self.save.fetch_max(micros(d), Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> LoadSnapshot {
        LoadSnapshot {
            lock_wait_us: u64::from(self.lock_wait.load(Ordering::Relaxed)),
            lock_held_us: u64::from(self.lock_held.load(Ordering::Relaxed)),
            away_us: u64::from(self.away.load(Ordering::Relaxed)),
            save_us: u64::from(self.save.load(Ordering::Relaxed)),
        }
    }
}

/// Microseconds as milliseconds with one decimal, rounded half up to the tenth, in integers.
fn ms(us: u64) -> String {
    let tenths = us.saturating_add(50) / 100;
    format!("{}.{} ms", tenths / 10, tenths % 10)
}

/// The `load:` line (spec 080 R2).
pub fn load_line(snapshot: &LoadSnapshot) -> String {
    format!(
        "load: longest since boot: lock wait {}, lock held {}, away from the radio {}, save {}",
        ms(snapshot.lock_wait_us),
        ms(snapshot.lock_held_us),
        ms(snapshot.away_us),
        ms(snapshot.save_us)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn us(n: u64) -> Duration {
        Duration::from_micros(n)
    }

    #[test]
    fn a_new_meter_prints_zero_everywhere() {
        assert_eq!(
            load_line(&LoadMeter::new().snapshot()),
            "load: longest since boot: lock wait 0.0 ms, lock held 0.0 ms, away from the radio 0.0 ms, save 0.0 ms"
        );
    }

    #[test]
    fn figures_are_rounded_half_up_to_the_tenth() {
        let m = LoadMeter::new();
        m.record_lock_wait(us(49));
        m.record_lock_held(us(50));
        m.record_away(us(1_896));
        m.record_save(us(3_770_400));
        assert_eq!(
            load_line(&m.snapshot()),
            "load: longest since boot: lock wait 0.0 ms, lock held 0.1 ms, away from the radio 1.9 ms, save 3770.4 ms"
        );
    }

    #[test]
    fn the_maximum_is_kept_and_a_smaller_value_ignored() {
        let m = LoadMeter::new();
        m.record_save(us(500));
        m.record_save(us(100));
        m.record_save(us(900));
        m.record_save(us(300));
        assert_eq!(m.snapshot().save_us, 900);
    }

    #[test]
    fn the_largest_value_does_not_overflow() {
        let m = LoadMeter::new();
        m.record_away(Duration::MAX);
        assert_eq!(m.snapshot().away_us, u64::from(u32::MAX));
        let line = load_line(&m.snapshot());
        assert!(line.contains("away from the radio 4294967.3 ms"), "{line}");
        // The line's own arithmetic saturates too, whatever a snapshot holds.
        let line = load_line(&LoadSnapshot {
            away_us: u64::MAX,
            ..LoadSnapshot::default()
        });
        assert!(
            line.contains("away from the radio 18446744073709551.6 ms"),
            "{line}"
        );
    }

    #[test]
    fn another_thread_reads_recorded_values_without_a_lock() {
        let m = Arc::new(LoadMeter::new());
        let writer = Arc::clone(&m);
        let handle = std::thread::spawn(move || {
            for n in 1..=1000u64 {
                writer.record_lock_held(us(n * 10));
            }
        });
        let mut last = 0;
        while !handle.is_finished() {
            let seen = m.snapshot().lock_held_us;
            assert!(seen.is_multiple_of(10) && seen <= 10_000, "{seen}");
            assert!(seen >= last, "a maximum never goes down");
            last = seen;
        }
        handle.join().unwrap();
        assert_eq!(m.snapshot().lock_held_us, 10_000);
    }
}
