//! The box announces itself on the network (spec 102, increment 110b of spec 110): the mDNS
//! service `_solite._tcp` on port 80 through ESP-IDF's `mdns` managed component, with the box's
//! name as host name (`solite-<6 hex>.local` resolves) and instance, and the TXT Sowel's attach
//! form reads (`name`, `version`, `attached`). The serving loop (`wifi::run`) starts it once the
//! box has an address and its server, and keeps `attached` in step with the link. A failure is
//! one logged line; the box serves as before.

use std::sync::{Mutex, MutexGuard, PoisonError};

use esp_idf_svc::mdns::EspMdns;

use crate::wifi::HTTP_PORT;

/// The service, as Sowel's `annex-discovery.ts` looks it up (`_solite._tcp.local`).
const SERVICE: &str = "_solite";
const PROTOCOL: &str = "_tcp";
/// The TXT key Sowel reads as `1`/`0`.
const ATTACHED_KEY: &str = "attached";
/// How often the serving loop reads the link's state once the announce runs, in milliseconds:
/// an attach or a detach reaches the TXT within this; Sowel's form reads it within 10 s.
pub const POLL_MS: u64 = 2_000;
/// How long after a start that failed (no memory for the component's task, for one) the serving
/// loop tries again, in milliseconds; the failure is logged once.
pub const RETRY_MS: u64 = 60_000;

/// The component's handle, for the whole run once started (its drop would send the goodbye).
static ANNOUNCE: Mutex<Option<EspMdns>> = Mutex::new(None);

fn announce() -> MutexGuard<'static, Option<EspMdns>> {
    ANNOUNCE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn flag(attached: bool) -> &'static str {
    if attached { "1" } else { "0" }
}

/// Starts the announce with the box's name and the link's state now. A second call changes
/// nothing (the component is taken once).
pub fn start(name: &str, attached: bool) -> Result<(), String> {
    let mut guard = announce();
    if guard.is_some() {
        return Ok(());
    }
    let mut mdns = EspMdns::take().map_err(|e| format!("mdns: cannot start ({e})"))?;
    mdns.set_hostname(name)
        .map_err(|e| format!("mdns: cannot set the host name ({e})"))?;
    mdns.set_instance_name(name)
        .map_err(|e| format!("mdns: cannot set the instance name ({e})"))?;
    mdns.add_service(
        Some(name),
        SERVICE,
        PROTOCOL,
        HTTP_PORT,
        &[
            ("name", name),
            ("version", solite_core::VERSION),
            (ATTACHED_KEY, flag(attached)),
        ],
    )
    .map_err(|e| format!("mdns: cannot add the service ({e})"))?;
    log::info!(
        "mdns: announcing {name} as {SERVICE}.{PROTOCOL} on port {HTTP_PORT}, attached {}",
        flag(attached)
    );
    *guard = Some(mdns);
    Ok(())
}

/// True once `start` succeeded.
pub fn running() -> bool {
    announce().is_some()
}

/// Sets the TXT `attached` item again (an attach or a detach).
pub fn set_attached(attached: bool) -> Result<(), String> {
    let mut guard = announce();
    let Some(mdns) = guard.as_mut() else {
        return Ok(());
    };
    mdns.set_service_txt_item(SERVICE, PROTOCOL, ATTACHED_KEY, flag(attached))
        .map_err(|e| format!("mdns: cannot set attached ({e})"))?;
    log::info!("mdns: attached {}", flag(attached));
    Ok(())
}
