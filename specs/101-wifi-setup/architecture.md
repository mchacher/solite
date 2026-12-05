# Architecture: Spec 101

## Overview

```
 power-on boot ──► firmware main.rs (run_radio)
                    │ network choice (D24) = Wi-Fi
                    │ settings? power-on? ──► core portal::opening(...)  → Now | AfterFallback | Never
                    ▼
 firmware wifi.rs: one EspWifi for the whole run (with or without settings)
   STA only ──(Now / fallback fires)──► APSTA: AP "Solite-<6 hex>" 172.31.255.1/24, 1 station
        ▲                                 │  DHCP server offers 172.31.255.1 as DNS
        │                                 │  wifi-dns thread (UDP 53) ── core portal::dns::answer
        │                                 ▼
        │                      core portal::Portal (Arc<Mutex<_>>, never the home's lock)
        │                        ▲ events: ScanDone, PhoneJoined/Left, Joined(ip), Disconnected(code),
        │                        │         StoredJoined, SaveResult, tick(now)
        │                        │ actions: Scan, Join(settings), PauseStored/ResumeStored, Save(settings),
        │                        │          CloseAp, StartSntp
        │                        ▼
                │        http_server.rs / live_ws.rs: core portal::reach_of(local, peer)
        │             peer in 172.31.255.0/24 or local == 172.31.255.1 ? Reach::Setup{name} : Reach::Lan{name}
        │             Setup ──► core api::handle_setup(portal, request) (files, 302, 3 routes, 403)
        │             Lan   ──► core api::handle_guarded (unchanged)
        └── CloseAp (joined + 120 s, stored network joined, window over) ◄─┘

 Mac host: --wifi-setup → Reach::Setup for every request, portal::sim::SimulatedWifi driven by a
 host thread on the same Portal (no ESP-IDF anywhere in the logic).

 UI: ui/wifi.html (second Vite entry) → src/wifi/main.tsx → WifiSetupPage
        polls GET /api/v1/system/wifi every 2 s; GET .../networks; POST /api/v1/system/wifi
```

The core owns every rule (when to open, the join's outcome, the list, the routes' JSON, the DNS
answer, the timings); the firmware moves ESP-IDF to what the portal's actions say and feeds it the
driver's events, as `wifi.rs` already does with `Backoff` and the lines. The portal is a state
machine with inputs (events, the monotonic time) and outputs (actions), so the Mac tests drive it
with no radio, and the host's simulated Wi-Fi is one more driver of the same machine.

## Data

| Name | Type | Where | Bound |
| ---- | ---- | ----- | ----- |
| `Portal` | struct: state (`Closed`, `Open`, `Joining`, `Joined`, `Failed`), window end, linger end, last error, address, saved flag, phone present, scan list, last scan time, pending actions | core, `Arc<Mutex<Portal>>` held by the firmware's wifi loop and the HTTP server (and the host); PSRAM (over 512 B) | `MAX_NETWORKS` 20 entries; pending actions: one slot per kind (open, close, scan, join, pause, resume, save, start clock), a newer action replaces only its own kind, `save` never replaced or dropped before it is taken (R4.8) |
| `Network` | `{ssid: String, signal: u8, secure: bool}` | inside `Portal` | SSID at most 32 bytes |
| `JoinError` | enum `WrongPassword`, `NotFound`, `NoAddress`, `Failed` → `wrongPassword`... | core | |
| `Opening` | enum `Now`, `AfterFallback`, `Never(reason)` | core, decided once at boot | |
| constants | `SETUP_WINDOW_MS` (= `auth::presence::BOOT_CONFIRM_MS`, 600,000), `FALLBACK_MS` 120,000, `JOIN_TIMEOUT_MS` 30,000, `LINGER_MS` 120,000, `SCAN_MIN_INTERVAL_MS` 10,000, `MAX_NETWORKS` 20, `AP_ADDRESS` `[172, 31, 255, 1]`, `MAX_BODY_BYTES` 1024 | core `portal` | |
| `/data/wifi.json` | unchanged format (`WifiSettings::to_json`) | the box's FAT | 256 bytes (`MAX_WIFI_BYTES`) |

Nothing new is stored: the portal lives in RAM for the boot, and `wifi.json` keeps its format, so
a rollback to an older release reads it.

`Debug` of `Portal`, `Network` and every action holds no SSID of the home (the chosen one) and no
password (as `WifiSettings`'s `Debug`); the scan list's names are not logged either.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/portal/mod.rs` (new) | `Portal`, `Opening`, `opening(choice, settings_usable, power_on)`, the constants, `on_event`, `tick`, `take_actions`, `status(now)`, `request_join`, `request_scan`; the scan list's normalising (bound, one per SSID, sort, hidden and non-UTF-8 dropped, signal buckets); the 172.31.255.0/24 rule that skips the linger |
| `crates/core/src/portal/routes.rs` (new) | `ROUTES` (the three), `route(portal, request, now) -> Response`: the status, the list, the join (body checked with `network::wifi_settings`'s rules through a typed struct with `deny_unknown_fields`), 409s, 413 over 1 KB, 415, the 302 of R3.2, the 403 `Wi-Fi setup only` |
| `crates/core/src/portal/dns.rs` (new) | `answer(query: &[u8], address: [u8; 4]) -> Option<Vec<u8>>` (R6.1), at most 512 bytes in and out |
| `crates/core/src/portal/sim.rs` (new) | `SimulatedWifi`: the four synthetic networks and their rules (R7.1); `step(&mut Portal, now)` applies the portal's actions with the simulated outcomes and delays |
| `crates/core/src/network.rs` | `join_error(code: u16) -> JoinError` (R4.2); `ap_ssid(host_name) -> String` (`Solite-<6 hex>`) |
| `crates/core/src/lib.rs` | `pub mod portal;` |
| `crates/core/src/api/mod.rs` | `Reach::Setup { name }` (a `&str` only: `Reach` stays `Copy`, `PartialEq`, `Eq`); `host_allowed` accepts any host under `Setup`; a new `handle_setup(portal: &Mutex<Portal>, request, now) -> Reply`, which the callers use instead of `handle_guarded` when the reach is `Setup` (files through `static_files::route`, `/`, `/index.html` and foreign hosts to the 302, non-GET foreign hosts 403, the three routes, every other `/api/v1` 403); `handle_guarded` given a `Setup` request answers 403 `Wi-Fi setup only` (a caller's mistake never reaches the home) |
| `crates/core/src/api/static_files.rs` | `wifi.html` served at `/wifi.html` (today only `/` and `/assets/<name>`), `is_index` true for it too (`no-cache`) |
| `crates/ui-embed/src/lib.rs` | `collect` takes `wifi.html` beside `index.html` (optional: an older `dist/` without it still builds), within `MAX_UI_FILES`; its tests |
| `crates/core/src/portal/mod.rs` (reach) | `reach_of(local: Ipv4Addr, peer: Ipv4Addr) -> bool` (true for the setup reach) |
| `crates/core/src/api/sowel.rs` | the `Reach` match's new arm (`Setup { name, .. } => name`) |
| `crates/core/tests/portal.rs` (new) | the portal's, routes' and DNS tests (plan's table) |
| `crates/core/tests/sowel_contract.rs` | Solite's routes read from `api::ROUTES` and `portal::ROUTES` |
| `crates/core/tests/memory_worst_case.rs` | the header lists `portal::MAX_NETWORKS` as "not held by the engine" |
| `crates/host/src/main.rs` | `--wifi-setup` (needs `--serve`), usage text |
| `crates/host/src/serve.rs` | with the flag: a `Portal` opened at start, a thread driving `SimulatedWifi` every 100 ms at `--speed`, `Reach::Setup` and `handle_setup` for every request |
| `crates/host/src/ws.rs` | under the setup reach, `/ws` closed with 4003 |
| `crates/host/tests/wifi_setup.rs` (new) | the host serving under `--wifi-setup`: the 302, the page's file, the three routes, 403 on `/api/v1/zones`, `/ws` 4003, the 404 of the routes without the flag |
| `firmware/src/wifi.rs` | `EspWifi` built whenever the choice is Wi-Fi (settings or not); a `Portal` driver in `run`: switches to `Configuration::Mixed` (APSTA) with `AccessPointConfiguration { ssid: ap_ssid, auth_method: None, max_connections: 1, channel: 1 }` when the portal opens, sets the AP interface to 172.31.255.1/24 and the DHCP server's DNS offer (`esp_netif_dhcps_option` `ESP_NETIF_DOMAIN_NAME_SERVER` and `esp_netif_set_dns_info` on the AP interface), scans (2.4 GHz channels, hidden networks off) and reads at most 40 records with `esp_wifi_scan_get_ap_records` into a PSRAM buffer (about 3.2 KB; the driver's order is not promised to be by signal, so the core keeps the 20 strongest of the 40), then `esp_wifi_clear_ap_list` (R8.1; not `EspWifi::scan`, which reads every record), in `run`'s thread, joins by setting the client configuration, writes `wifi.json` on `Save`, starts SNTP at the join, back to `Configuration::Client` on `CloseAp`; `WifiEvent::ApStaConnected`/`ApStaDisconnected` feed the portal; the loop wakes every 250 ms while the portal is open |
| `firmware/src/captive_dns.rs` (new) | the `wifi-dns` thread: one UDP socket on 172.31.255.1:53, `portal::dns::answer`, stopped by a flag when the AP closes (a 1 s receive timeout so the flag is read) |
| `firmware/src/http_server.rs` | each request's reach from the connection's local and peer addresses (`httpd_req_to_sockfd`, then `lwip_getsockname` and `lwip_getpeername`) through `portal::reach_of`; `Setup` → `api::handle_setup`, else `Reach::Lan` and `handle_guarded` (the three places that build a `Request`, lines 168, 608, 990); an address that cannot be read is the setup reach (fail closed) |
| `firmware/src/live_ws.rs` | `/ws` (line 240) applies `reach_of` the same way: the setup reach is closed with 4003 |
| `firmware/src/main.rs` | `run_radio`: the station starts with `Option<WifiSettings>`; `portal::opening` with the reset reason; the portal shared with the server |
| `firmware/sdkconfig.radio.defaults` | `CONFIG_LWIP_MAX_SOCKETS=18`, its comment (R6.2) |
| `ui/wifi.html` (new) | the second entry's HTML |
| `ui/vite.config.ts` | `build.rollupOptions.input`: `index.html` and `wifi.html` |
| `ui/src/wifi/main.tsx`, `WifiSetupPage.tsx`, `texts.ts`, `api.ts` (new) | the page (R5), its two languages, its three fetches (plain `fetch`, no session store) |
| `ui/src/wifi/WifiSetupPage.test.tsx` (new) | the page's tests |
| `ui/scripts/check-bundle-budget.mjs` | a second line: `wifi.html`'s first load under 25 KB gzip; the main page's line unchanged |
| `scripts/box-session.sh` (boot check) | its patterns read no `wifi-setup:` line as a failure (checked at step 8) |
| `docs/living-spec/README.md` | the delta |
| `docs/decisions.md` | D127 |
| `docs/sowel-subset.md` | three deviation rows |
| `docs/memory-budget.md` | the hotspot's row (E) |
| `docs/architecture.md`, `docs/release.md`, `docs/commands.md` | the "No longer true" lines |
| `scripts/box-session.sh` | a person's check (H) for the hotspot, printed in the plan of a radio session; no automatic step (the hotspot needs a phone) |

## What is reused (1.3)

- `network::wifi_settings` and `WifiSettings` (bounds, validation, `to_json`, the `Debug` that
  hides the password): the POST body is checked by the same rules, and `wifi.json` keeps its text.
- `network::Backoff`, `retry_line`, `connected_line`, `wifi_reason`: the stored network's retries
  and lines are today's.
- `auth::presence::BOOT_CONFIRM_MS` and the firmware's `reset_reason() == ResetReason::PowerOn`
  (as `radio_engine.rs:387` does for `BootPresence`): the same window and the same boot kinds.
- `api::host_allowed`, `NAME_SUFFIXES`, `private_ipv4`: the box's own host in R3.2.
- `api::static_files::route`: the page and its assets are files of the embedded interface (it
  learns `wifi.html`).
- The host's `--force-safe-mode` (spec 092) as the pattern of a host flag that needs `--serve`.
- `AuthScreen` and the button classes of `SetupPage.tsx` for the page's look (imported by the second
  entry; the check of the bundle line says whether they pull too much, in which case the frame is
  copied with Sowel's classes).
- The console's write of `wifi.json` (`storage::write_text(WIFI_FILE, ...)`, `console.rs:112`).
