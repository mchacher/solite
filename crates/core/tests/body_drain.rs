//! Dropping what is left of a refused upload's body (the box does it before it closes, so that
//! the client reads the refusal instead of a reset).

use std::cell::Cell;
use std::io::{Error, Read, Result};

use solite_core::api::drain::{
    BODY_LIMIT_MS, BodyFailure, DRAIN_BUFFER_BYTES, DRAIN_LIMIT_MS, drain_body, read_body,
};

/// A reader of `left` bytes, at most 700 per read, that then fails or ends; it records what it
/// was asked.
struct Body {
    left: usize,
    fail_when_empty: bool,
    asked: usize,
    biggest: usize,
}

impl Body {
    fn new(left: usize, fail_when_empty: bool) -> Self {
        Body {
            left,
            fail_when_empty,
            asked: 0,
            biggest: 0,
        }
    }
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        self.biggest = self.biggest.max(buffer.len());
        if self.left == 0 && self.fail_when_empty {
            return Err(Error::other("timeout"));
        }
        let count = buffer.len().min(self.left).min(700);
        self.left -= count;
        self.asked += count;
        Ok(count)
    }
}

fn frozen() -> impl FnMut() -> u64 {
    || 0
}

#[test]
fn the_whole_remaining_body_is_drained() {
    let mut body = Body::new(5000, false);
    let dropped = drain_body(&mut body, 5000, &mut frozen(), DRAIN_LIMIT_MS);
    assert_eq!(dropped, 5000);
    assert_eq!(body.left, 0);
    assert!(body.biggest <= DRAIN_BUFFER_BYTES);
}

#[test]
fn a_reader_that_times_out_halfway_stops_the_drain() {
    let mut body = Body::new(2000, true);
    let dropped = drain_body(&mut body, 5000, &mut frozen(), DRAIN_LIMIT_MS);
    assert_eq!(dropped, 2000);
}

#[test]
fn an_endless_reader_is_stopped_by_the_deadline() {
    struct Endless;
    impl Read for Endless {
        fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
            Ok(buffer.len())
        }
    }
    let clock = Cell::new(0u64);
    let mut now = || {
        clock.set(clock.get() + 100);
        clock.get()
    };
    let dropped = drain_body(&mut Endless, usize::MAX, &mut now, DRAIN_LIMIT_MS);
    assert!(dropped > 0);
    // About 100 readings of the clock fit in the limit: a bounded number of reads.
    assert!(dropped <= 101 * DRAIN_BUFFER_BYTES, "dropped {dropped}");
}

#[test]
fn nothing_is_read_when_nothing_remains() {
    let mut body = Body::new(100, false);
    assert_eq!(drain_body(&mut body, 0, &mut frozen(), DRAIN_LIMIT_MS), 0);
    assert_eq!(body.asked, 0);
    assert_eq!(body.biggest, 0);
}

#[test]
fn never_more_than_the_declared_length_is_read() {
    let mut body = Body::new(10_000, false);
    let dropped = drain_body(&mut body, 1500, &mut frozen(), DRAIN_LIMIT_MS);
    assert_eq!(dropped, 1500);
    assert_eq!(body.asked, 1500);
}

// ---- Receiving an ordinary body ----

/// A client that sends `per_read` bytes at each read, `gap_ms` apart on the shared clock.
struct Slow<'a> {
    clock: &'a Cell<u64>,
    gap_ms: u64,
    per_read: usize,
    left: usize,
}

impl Read for Slow<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        self.clock.set(self.clock.get() + self.gap_ms);
        let count = buffer.len().min(self.per_read).min(self.left);
        buffer[..count].fill(b'x');
        self.left -= count;
        Ok(count)
    }
}

#[test]
fn a_client_that_sends_a_byte_a_second_is_cut_at_10_seconds() {
    // Each byte comes well before the 2 s of silence that end a request: only a total ends it.
    let clock = Cell::new(500);
    let mut client = Slow {
        clock: &clock,
        gap_ms: 1_000,
        per_read: 1,
        left: 200,
    };
    let mut body = [0u8; 200];
    let result = read_body(&mut client, &mut body, &mut || clock.get(), BODY_LIMIT_MS);
    assert_eq!(BODY_LIMIT_MS, 10_000);
    assert_eq!(result, Err(BodyFailure::TimedOut));
    assert_eq!(clock.get(), 10_500, "10 s after its start");
}

#[test]
fn the_longest_body_over_a_slow_but_steady_link_is_received_whole() {
    let clock = Cell::new(0);
    let mut client = Slow {
        clock: &clock,
        gap_ms: 200,
        per_read: 1_400,
        left: solite_core::api::MAX_BODY_BYTES,
    };
    let mut body = vec![0u8; solite_core::api::MAX_BODY_BYTES];
    let result = read_body(&mut client, &mut body, &mut || clock.get(), BODY_LIMIT_MS);
    assert_eq!(result, Ok(()));
    assert!(body.iter().all(|b| *b == b'x'));
}

#[test]
fn a_body_that_stops_is_told_apart_from_a_client_that_left() {
    struct Failing(std::io::ErrorKind);
    impl Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> Result<usize> {
            Err(self.0.into())
        }
    }
    let mut body = [0u8; 8];
    let mut read =
        |reader: &mut dyn Read| read_body(reader, &mut body, &mut frozen(), BODY_LIMIT_MS);
    let silent = &mut Failing(std::io::ErrorKind::TimedOut);
    assert_eq!(read(silent), Err(BodyFailure::TimedOut));
    let gone = &mut Failing(std::io::ErrorKind::ConnectionReset);
    assert_eq!(read(gone), Err(BodyFailure::Closed));
    assert_eq!(read(&mut Body::new(3, false)), Err(BodyFailure::Closed));
    // An empty body asks for nothing.
    let mut none = Failing(std::io::ErrorKind::TimedOut);
    assert_eq!(
        read_body(&mut none, &mut [], &mut frozen(), BODY_LIMIT_MS),
        Ok(())
    );
}
