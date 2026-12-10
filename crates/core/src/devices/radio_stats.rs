//! What the radio heard from the paired devices (spec 114): the time of the last message and the
//! count per minute over the last hour. Fixed size; nothing grows with devices or time. In RAM
//! only: lost at a restart.

use crate::home::CLOCK_SET_AFTER_MS;

/// Minutes of history kept: the ring's size, and the window of `per_hour`.
const MINUTES: usize = 60;
const MINUTE_MS: u64 = 60_000;

/// The last message of a paired device and the messages per minute of the last hour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RadioStats {
    /// Wall time (ms) of the last counted message.
    last_message: Option<u64>,
    /// Wall time (ms) of the engine's first turn.
    started: Option<u64>,
    /// 60 slots keyed by the minute's number (`now / 60_000`): (minute, count). A slot is reused
    /// when its minute is older; a count saturates at `u16::MAX`.
    minutes: [(u32, u16); MINUTES],
}

impl Default for RadioStats {
    fn default() -> Self {
        RadioStats {
            last_message: None,
            started: None,
            minutes: [(0, 0); MINUTES],
        }
    }
}

fn minute_of(now: u64) -> u32 {
    u32::try_from(now / MINUTE_MS).unwrap_or(u32::MAX)
}

impl RadioStats {
    /// The engine's first turn; the later calls change nothing.
    pub(crate) fn start(&mut self, now: u64) {
        self.started.get_or_insert(now);
    }

    /// A paired device's message at `now`.
    pub(crate) fn record(&mut self, now: u64) {
        self.last_message = Some(now);
        let minute = minute_of(now);
        let slot = &mut self.minutes[minute as usize % MINUTES];
        if slot.0 != minute {
            *slot = (minute, 0);
        }
        slot.1 = slot.1.saturating_add(1);
    }

    pub(crate) fn last_message(&self) -> Option<u64> {
        self.last_message
    }

    /// The messages of the last 60 minutes (the slots whose minute is 60 or more minutes old, or
    /// in the future, count nothing).
    pub(crate) fn per_hour(&self, now: u64) -> u32 {
        let minute = minute_of(now);
        self.minutes
            .iter()
            .filter(|(m, _)| *m <= minute && (minute - *m) < MINUTES as u32)
            .map(|(_, count)| u32::from(*count))
            .sum()
    }

    /// True when `now` is more than `limit_ms` past the last message, or past the start when
    /// there was none; false before the start is known.
    pub(crate) fn silent(&self, now: u64, limit_ms: u64) -> bool {
        self.last_message
            .or(self.started)
            .is_some_and(|reference| now.saturating_sub(reference) > limit_ms)
    }

    /// The clock was just set (D45): the dates still in 1970 move by `jump`. The ring's minutes
    /// stay: `per_hour` counts the minutes after the jump.
    pub(crate) fn shift_before_clock(&mut self, jump: u64) {
        for date in [&mut self.last_message, &mut self.started]
            .into_iter()
            .flatten()
        {
            if *date < CLOCK_SET_AFTER_MS {
                *date = date.saturating_add(jump);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;
    const T0: u64 = 1_800_000_000_000;

    #[test]
    fn a_message_is_counted() {
        let mut stats = RadioStats::default();
        stats.record(T0);
        assert_eq!(stats.last_message(), Some(T0));
        assert_eq!(stats.per_hour(T0), 1);
    }

    #[test]
    fn per_hour_sums_the_last_sixty_minutes() {
        let mut stats = RadioStats::default();
        stats.record(T0);
        stats.record(T0 + MIN);
        stats.record(T0 + MIN + 10);
        stats.record(T0 + 5 * MIN);
        assert_eq!(stats.per_hour(T0 + 5 * MIN), 4);
    }

    #[test]
    fn the_ring_holds_sixty_minutes_and_drops_the_oldest() {
        let mut stats = RadioStats::default();
        stats.record(T0);
        assert_eq!(stats.per_hour(T0 + 59 * MIN), 1);
        assert_eq!(stats.per_hour(T0 + 60 * MIN), 0);
        // The 61st minute reuses the first one's slot.
        stats.record(T0 + 60 * MIN);
        assert_eq!(stats.per_hour(T0 + 60 * MIN), 1);
    }

    #[test]
    fn a_count_saturates() {
        let mut stats = RadioStats::default();
        for _ in 0..70_000 {
            stats.record(T0);
        }
        assert_eq!(stats.per_hour(T0), u32::from(u16::MAX));
    }

    #[test]
    fn a_clock_going_backwards_does_not_panic_nor_make_silent() {
        let mut stats = RadioStats::default();
        stats.start(T0);
        stats.record(T0);
        assert_eq!(stats.per_hour(T0 - 10 * MIN), 0);
        assert!(!stats.silent(T0 - 10 * MIN, 10 * MIN));
        stats.record(T0 - 20 * MIN);
        assert!(!stats.silent(T0 - 30 * MIN, 10 * MIN));
    }

    #[test]
    fn silent_is_strictly_past_the_limit_from_the_last_message() {
        let mut stats = RadioStats::default();
        stats.start(T0);
        stats.record(T0 + 5 * MIN);
        let limit = 10 * MIN;
        assert!(!stats.silent(T0 + 5 * MIN + limit, limit));
        assert!(stats.silent(T0 + 5 * MIN + limit + 1, limit));
    }

    #[test]
    fn silent_before_any_message_counts_from_the_start() {
        let mut stats = RadioStats::default();
        stats.start(T0);
        stats.start(T0 + 3 * MIN); // the first turn only
        assert!(!stats.silent(T0 + 10 * MIN, 10 * MIN));
        assert!(stats.silent(T0 + 10 * MIN + 1, 10 * MIN));
    }

    #[test]
    fn the_clock_set_late_shifts_the_dates_and_not_the_minutes() {
        let mut stats = RadioStats::default();
        stats.start(1_000);
        stats.record(5 * MIN);
        let jump = T0;
        stats.shift_before_clock(jump);
        assert_eq!(stats.last_message(), Some(5 * MIN + jump));
        assert!(!stats.silent(5 * MIN + jump + 10 * MIN, 10 * MIN));
        assert!(stats.silent(5 * MIN + jump + 10 * MIN + 1, 10 * MIN));
        // The message of 1970 is not in the hour after the jump; a later one is.
        assert_eq!(stats.per_hour(jump), 0);
        stats.record(jump);
        assert_eq!(stats.per_hour(jump), 1);
        // A start already after the clock is not shifted again.
        let mut late = RadioStats::default();
        late.start(T0);
        late.shift_before_clock(jump);
        assert!(!late.silent(T0 + 10 * MIN, 10 * MIN));
    }

    #[test]
    fn not_silent_before_the_start_is_known() {
        let stats = RadioStats::default();
        assert!(!stats.silent(T0, 0));
    }
}
