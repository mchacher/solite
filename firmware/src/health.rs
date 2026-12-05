//! The health call (spec 081 R3): a thread of its own calls the box's own `GET /api/v1/health`
//! over loopback every `PERIOD_S` seconds, the way a browser would, so a server that no longer
//! answers is seen from outside its own code. The decision (how many failures, how long a
//! silence) is the core's `Watch`; this file makes the call and keeps three figures for it.
//!
//! A reply that starts with `HTTP/1.` is a success, whatever its status (a 503 in safe mode or
//! with every slot taken is the server answering). A refused connection, a timeout or a closed
//! connection with no status line is a failure. A socket the box cannot make (no descriptor, no
//! memory) is neither: it moves `ENDED` only.

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use solite_core::supervisor::{HealthFigures, SERVER_FAILURES, Watched};

use crate::job_thread::{self, StackPlace};
use crate::liveness;

/// Seconds between two calls.
const PERIOD_S: u64 = 30;
/// Connect, read and write timeout of a call.
const TIMEOUT: Duration = Duration::from_secs(5);
/// The thread's stack, in PSRAM (nothing it runs touches the flash, D83).
const STACK_BYTES: usize = 6 * 1024;
/// The port a hung server's call goes to (`watch-hooks` only): nothing listens there.
const CLOSED_PORT: u16 = 81;
const REQUEST: &[u8] =
    b"GET /api/v1/health HTTP/1.0\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";

/// True once a call succeeded since boot.
static SUCCEEDED_ONCE: AtomicBool = AtomicBool::new(false);
/// Failed calls in a row.
static FAILURES: AtomicU32 = AtomicU32::new(0);
/// Calls ended, whatever the outcome (wraps).
static ENDED: AtomicU32 = AtomicU32::new(0);

/// What the watch reads.
pub fn figures() -> HealthFigures {
    HealthFigures {
        succeeded_once: SUCCEEDED_ONCE.load(Ordering::SeqCst),
        failures: FAILURES.load(Ordering::SeqCst),
        ended: ENDED.load(Ordering::SeqCst),
    }
}

/// How a call ended.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Success,
    Failure,
    /// The call could not be made on this side (no socket): not the server's fault.
    Neither,
}

/// Sorts an I/O error: only what a server that does not answer produces is a failure.
fn sort(error: &std::io::Error) -> Outcome {
    match error.kind() {
        ErrorKind::ConnectionRefused
        | ErrorKind::TimedOut
        | ErrorKind::WouldBlock
        | ErrorKind::UnexpectedEof
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted => Outcome::Failure,
        _ => Outcome::Neither,
    }
}

/// One call of the health route.
fn call(port: u16) -> Outcome {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = match TcpStream::connect_timeout(&address, TIMEOUT) {
        Ok(stream) => stream,
        Err(e) => return sort(&e),
    };
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));
    if let Err(e) = stream.write_all(REQUEST) {
        return sort(&e);
    }
    let mut head = [0u8; 16];
    let mut have = 0;
    while have < head.len() {
        match stream.read(&mut head[have..]) {
            Ok(0) => return Outcome::Failure,
            Ok(n) => have += n,
            Err(e) => return sort(&e),
        }
        if have >= 7 {
            break;
        }
    }
    if !head[..have].starts_with(b"HTTP/1.") {
        return Outcome::Failure;
    }
    // Read the rest of the small answer (at most 512 bytes) so the close is clean, not a reset.
    let mut rest = [0u8; 128];
    let mut total = have;
    while total < 512 {
        match stream.read(&mut rest) {
            Ok(0) | Err(_) => break,
            Ok(n) => total += n,
        }
    }
    Outcome::Success
}

/// The thread's loop: a call, its figures, then the pause.
fn run(port: u16) {
    let mut logged = false;
    loop {
        // The hook: a hung server's call goes to a port nobody listens on.
        // (`hung` is false in every build without `watch-hooks`.)
        let target = if liveness::hung(Watched::Server) {
            CLOSED_PORT
        } else {
            port
        };
        match call(target) {
            Outcome::Success => {
                SUCCEEDED_ONCE.store(true, Ordering::SeqCst);
                FAILURES.store(0, Ordering::SeqCst);
            }
            Outcome::Failure => {
                let failures = FAILURES.fetch_add(1, Ordering::SeqCst) + 1;
                if !logged && failures >= SERVER_FAILURES && !SUCCEEDED_ONCE.load(Ordering::SeqCst)
                {
                    logged = true;
                    log::warn!("health: loopback unreachable");
                }
            }
            Outcome::Neither => {}
        }
        ENDED.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_secs(PERIOD_S));
    }
}

/// Starts the `health` thread for the server on `port`, once it runs. When it cannot start, logged:
/// the server is then not watched.
pub fn start(port: u16) {
    let started = job_thread::spawn(
        c"health",
        STACK_BYTES,
        StackPlace::Psram,
        job_thread::Placement::CORE_0,
        move || run(port),
    );
    if let Err(e) = started {
        log::error!("health: {e}, the server is not watched");
    }
}
