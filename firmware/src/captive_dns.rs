//! The setup hotspot's captive DNS (feature `radio`, spec 101 R6): one thread, one UDP socket on
//! the hotspot's address, port 53, answering with the core's `portal::dns::answer` until the
//! hotspot closes. The thread logs nothing (its stack is 4 KB, in PSRAM, so it never touches the
//! flash, D59): the caller reports a socket that cannot be made.

use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
use solite_core::portal::{AP_ADDRESS, dns};

/// The thread's stack, in PSRAM: a 512-byte packet lives on the heap, not on it.
const STACK_BYTES: usize = 4096;
/// A packet is read for this long before the stop flag is looked at.
const READ_TIMEOUT: Duration = Duration::from_secs(1);
/// A DNS packet over UDP is at most 512 bytes.
const PACKET_BYTES: usize = 512;

/// Binds the hotspot's address (the caller has waited for the interface to hold it) and starts the
/// thread. The returned flag stops it: set it when the hotspot closes, the socket is closed within
/// a second.
pub fn start() -> Result<Arc<AtomicBool>, String> {
    let socket = UdpSocket::bind(SocketAddr::from((AP_ADDRESS, 53))).map_err(|e| e.to_string())?;
    socket
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(|e| e.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    ThreadSpawnConfiguration {
        name: Some(c"wifi-dns"),
        stack_size: STACK_BYTES,
        pin_to_core: Some(Core::Core0),
        stack_alloc_caps: MallocCap::Spiram | MallocCap::Cap8bit,
        ..Default::default()
    }
    .set()
    .map_err(|e| e.to_string())?;
    let spawned = std::thread::Builder::new()
        .name("wifi-dns".into())
        .stack_size(STACK_BYTES)
        .spawn(move || serve(&socket, &flag));
    let _ = ThreadSpawnConfiguration::default().set();
    spawned.map(|_| stop).map_err(|e| e.to_string())
}

fn serve(socket: &UdpSocket, stop: &AtomicBool) {
    let mut packet = vec![0u8; PACKET_BYTES];
    while !stop.load(Ordering::SeqCst) {
        match socket.recv_from(&mut packet) {
            Ok((length, from)) => {
                if let Some(reply) = dns::answer(&packet[..length], AP_ADDRESS) {
                    let _ = socket.send_to(&reply, from);
                }
            }
            // The read timeout: look at the flag again.
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            // Anything else: a pause, not a spin.
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}
