//! The box announces itself on the network (spec 102, increment 110b of spec 110): the mDNS
//! service `_solite._tcp` on port 80 through ESP-IDF's `mdns` component (vendored, `vendor/mdns`), with the box's
//! name as host name (`solite-<6 hex>.local` resolves) and instance, and the TXT Sowel's attach
//! form reads (`name`, `version`, `attached`). The serving loop (`serving::run`) starts it once
//! the box has an address and its server, on whichever link is up, and keeps `attached` in step
//! with the link. The alias `solite.local` (spec 109 R3) is a delegated host name for the box's
//! current address, added when nobody answers it (the decision is the core's `network::Alias`).
//! A failure is one logged line; the box serves as before.

use std::ffi::CString;
use std::net::Ipv4Addr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use esp_idf_svc::mdns::EspMdns;
use esp_idf_svc::sys::{
    ESP_IPADDR_TYPE_V4, esp_ip4_addr_t, mdns_delegate_hostname_add,
    mdns_delegate_hostname_set_address, mdns_ip_addr_t, mdns_query_a,
};
use solite_core::network::{ALIAS, ALIAS_QUERY_MS};

use crate::serving::HTTP_PORT;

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

/// Asks the network for `solite.local` for `ALIAS_QUERY_MS` (blocks the caller that long at
/// most): the address that answered, or `None`.
#[allow(unsafe_code)]
pub fn query_alias() -> Option<Ipv4Addr> {
    let name = CString::new(ALIAS).ok()?;
    let mut answer = esp_ip4_addr_t { addr: 0 };
    // SAFETY: the name is NUL-terminated and outlives the call; ESP-IDF writes one IPv4 address
    // into `answer`. The component runs (the caller checked `running`).
    let code = unsafe { mdns_query_a(name.as_ptr(), ALIAS_QUERY_MS, &mut answer) };
    // lwIP keeps the address in network order: its bytes in memory are the octets.
    (code == 0 && answer.addr != 0).then(|| Ipv4Addr::from(answer.addr.to_le_bytes()))
}

/// One IPv4 address, as the component's address list takes it.
fn address_list(address: Ipv4Addr) -> mdns_ip_addr_t {
    let mut item = mdns_ip_addr_t::default();
    item.addr.type_ = ESP_IPADDR_TYPE_V4 as u8;
    item.addr.u_addr.ip4.addr = u32::from_le_bytes(address.octets());
    item.next = std::ptr::null_mut();
    item
}

/// Adds the alias `solite.local` for `address` (`mdns: solite.local for <address>`).
#[allow(unsafe_code)]
pub fn add_alias(address: Ipv4Addr) -> Result<(), String> {
    let name = CString::new(ALIAS).map_err(|e| e.to_string())?;
    let list = address_list(address);
    // SAFETY: the name and the one-item list outlive the call; the component copies both.
    let code = unsafe { mdns_delegate_hostname_add(name.as_ptr(), &list) };
    if code != 0 {
        return Err(format!("mdns: cannot add {ALIAS}.local (error {code})"));
    }
    log::info!("mdns: {ALIAS}.local for {address}");
    Ok(())
}

/// Moves the alias to the box's new address.
#[allow(unsafe_code)]
pub fn move_alias(address: Ipv4Addr) -> Result<(), String> {
    let name = CString::new(ALIAS).map_err(|e| e.to_string())?;
    let list = address_list(address);
    // SAFETY: as `add_alias`.
    let code = unsafe { mdns_delegate_hostname_set_address(name.as_ptr(), &list) };
    if code != 0 {
        return Err(format!("mdns: cannot move {ALIAS}.local (error {code})"));
    }
    log::info!("mdns: {ALIAS}.local for {address}");
    Ok(())
}
