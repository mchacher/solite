//! Reading a request's body within a bounded time: an ordinary one whole (`read_body`), and what is
//! left of a refused upload, so that the refusal reaches the client (`drain_body`).
//!
//! A refused upload (a restore with a wrong password, an update with a bad header) is answered
//! while most of its body is still on the way. A socket closed with unread received bytes ends
//! with a reset, and the client loses the answer. The box therefore reads the rest of the body
//! and drops it before it closes, within a bound.

use std::io::{ErrorKind, Read};

/// The most time (ms) spent reading the rest of a refused upload. It covers a 2 MB body over Wi-Fi
/// at a slow but steady rate, and a client that stalls or sends forever cannot keep the job's
/// thread longer: past it the connection closes (with a reset, as before).
pub const DRAIN_LIMIT_MS: u64 = 10_000;

/// The one buffer of a drain, on the stack (the jobs' threads have 10 KB and 16 KB of it).
pub const DRAIN_BUFFER_BYTES: usize = 1024;

/// Reads and drops up to `remaining` bytes of `reader`; returns how many were dropped. Stops at
/// the declared length, at the end of the reader, at its first error (a socket timeout included),
/// or once `now_ms` (a monotonic clock) is `limit_ms` past its first reading, checked between
/// two reads.
pub fn drain_body(
    reader: &mut dyn Read,
    remaining: usize,
    now_ms: &mut dyn FnMut() -> u64,
    limit_ms: u64,
) -> usize {
    let started = now_ms();
    let mut buffer = [0u8; DRAIN_BUFFER_BYTES];
    let mut dropped = 0;
    while dropped < remaining {
        if now_ms().saturating_sub(started) >= limit_ms {
            break;
        }
        let want = buffer.len().min(remaining - dropped);
        match reader.read(&mut buffer[..want]) {
            Ok(0) | Err(_) => break,
            Ok(count) => dropped += count,
        }
    }
    dropped
}

/// The most time (ms) an ordinary request's body may take to arrive, from its first read. The
/// server's own wait (`HTTPD_RECV_WAIT_SECS`) is a silence, not a total: without this one a
/// client that sends a byte every second holds a worker for hours. The streamed bodies (the update,
/// the restore) have their own rules: they are read only once the caller is known.
pub const BODY_LIMIT_MS: u64 = 10_000;

/// Why a body was not received whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyFailure {
    /// Nothing came for the server's wait, or the body took longer than its limit: 408.
    TimedOut,
    /// The client is gone: there is nobody to answer.
    Closed,
}

/// Fills `buffer` (as long as the declared length) from `reader`. `now_ms` is a monotonic clock,
/// checked between two reads: past `limit_ms` since the start the body is given up. A read that
/// fails with `TimedOut` is the server's silence; an early end or any other error is a client
/// that left.
pub fn read_body(
    reader: &mut dyn Read,
    buffer: &mut [u8],
    now_ms: &mut dyn FnMut() -> u64,
    limit_ms: u64,
) -> Result<(), BodyFailure> {
    let started = now_ms();
    let mut received = 0;
    while received < buffer.len() {
        if now_ms().saturating_sub(started) >= limit_ms {
            return Err(BodyFailure::TimedOut);
        }
        match reader.read(&mut buffer[received..]) {
            Ok(0) => return Err(BodyFailure::Closed),
            Ok(count) => received += count,
            Err(e) if e.kind() == ErrorKind::TimedOut => return Err(BodyFailure::TimedOut),
            Err(_) => return Err(BodyFailure::Closed),
        }
    }
    Ok(())
}
