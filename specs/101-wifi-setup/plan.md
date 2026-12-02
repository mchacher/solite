# Plan: Spec 101

Effort by risk (docs/agents.md): a **critical** change (firmware, network, security): a Sonnet
implementer per block with a precise brief, an Opus review aimed at the risks: the setup reach
reaching a home route, a password or an SSID in a log line, the window not closing, internal RAM.
Every command that prints more than a few lines runs as `sh scripts/quiet.sh <command>`.

## Steps

- [x] 1. Living spec updated (the delta of `spec.md`), D127 in `docs/decisions.md`, the deviation
      rows in `docs/sowel-subset.md`, the "No longer true" lines. Count today's embedded files against
      `MAX_UI_FILES` (32).
- [x] 2. Core types and rules: `network::join_error`, `network::ap_ssid`; `portal/mod.rs`
      (`Portal`, `opening`, events, actions, timings, the list); tests first (the table below).
- [x] 3. Core routes and DNS: `portal/routes.rs`, `portal/dns.rs`, `portal::reach_of`,
      `Reach::Setup`, `handle_setup` in `api/mod.rs`, `sowel.rs`, `static_files.rs` (`wifi.html`,
      `no-cache`), `crates/ui-embed` (`collect` takes `wifi.html`); the contract test reads `portal::ROUTES`; the worst case's header line.
- [x] 4. Host adapter: `portal/sim.rs`, `--wifi-setup` in `main.rs` and `serve.rs`, `/ws` 4003 in
      `ws.rs`; `crates/host/tests/wifi_setup.rs`.
- [x] 5. Firmware adapter: `wifi.rs` (APSTA, the driver of the portal), `captive_dns.rs`,
      `http_server.rs` and `live_ws.rs` (the reach by local address), `main.rs`,
      `sdkconfig.radio.defaults`. The radio image builds (`sh scripts/validate.sh --only
      firmware`); its size line noted. No flash.
- [x] 6. API in Sowel's format: the three routes (step 3); not applicable beyond them (no Sowel
      route changes).
- [x] 7. Interface: `ui/wifi.html`, `vite.config.ts`, `ui/src/wifi/*`, the budget line; a screenshot
      of each state (list, password, joining, joined, failed, closed) from the Mac host with
      `--wifi-setup`, for the demo.
- [x] 8. `docs/memory-budget.md` row (E), `docs/architecture.md`, `docs/commands.md`,
      `docs/release.md`, `scripts/box-session.sh`'s person's check text, and its boot check's patterns
      read against a log with `wifi-setup:` lines (none is a failure).
- [x] 9. `sh scripts/validate.sh --changed`, then `--pre-merge`.
- [ ] 10. Review (Opus `code-reviewer`), blocking findings fixed.
- [ ] 11. The box check, **with the user present and the USB cable at hand** (D54; the flash needs
      their yes): the steps of "How the user will check it", result written in `spec.md`.

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| `network::join_error` | Codes 15, 202, 204 | `WrongPassword` |
| `network::join_error` | Codes 201, 210, 211, 212 | `NotFound` |
| `network::join_error` | Code 8 (leaving), 0, 999 | `Failed` |
| `network::ap_ssid` | `solite-ab12cd` | `Solite-ab12cd` |
| `portal::opening` | Wi-Fi, no settings, power-on | `Now` |
| `portal::opening` | Wi-Fi, settings refused or unreadable, power-on | `Now` |
| `portal::opening` | Wi-Fi, valid settings, power-on | `AfterFallback` |
| `portal::opening` | Wi-Fi, no settings, software restart / panic / watchdog | `Never` with the "not a power-on" reason |
| `portal::opening` | Choice Ethernet, no settings, power-on | `Never` (ethernet) |
| `portal::opening` | Safe mode does not enter the decision (the function takes no mode) | same results as normal mode |
| `portal::reach_of` | peer 172.31.255.7, local 172.31.255.1 | setup |
| `portal::reach_of` | peer 172.31.255.7, local 192.168.1.42 (the station's address, a hand-set route) | setup |
| `portal::reach_of` | peer 192.168.1.10, local 192.168.1.42 | not setup (home) |
| `portal::reach_of` | peer 192.168.1.10, local 172.31.255.1 | setup |
| `Portal` (open) | `Now` at t=0 | actions `OpenAp`, `Scan`; status `open`, `closesIn` 600 |
| `Portal` (open) | Fallback: no `StoredJoined` by t=120 s | no action at 119,999 ms; `OpenAp` at 120,000 ms, `closesIn` 480 |
| `Portal` (open) | Fallback: `StoredJoined` at t=60 s | never opens; later ticks give no action |
| `Portal` (open) | Fallback: `StoredJoined` after the AP opened, no phone | `CloseAp` (`stored network joined`), state closed |
| `Portal` (open) | Fallback: `StoredJoined` while a phone is on the page | `CloseAp` at once; status unreachable afterwards (closed) |
| `Portal` (window) | No phone, t reaches 600 s | `CloseAp` (`time`) |
| `Portal` (window) | Join started at 590 s, joined at 600+10 s | no close at 600; `Joined`, linger to 610+120 s, then `CloseAp` (`joined`) |
| `Portal` (window) | Join started at 590 s, fails at 620 s | `CloseAp` (`time`) right after the failure |
| `Portal` (join) | `request_join` valid while open | actions `PauseStored`, `Join`; status `joining` |
| `Portal` (join) | `Joined(192.168.1.42)` | actions `Save(settings)`, `StartSntp`; status `joined`, address, after `SaveResult(Ok)` `saved` true; `CloseAp` 120 s later |
| `Portal` (join) | `Joined` then `SaveResult(Err)` | status `joined`, `saved` false; still closes 120 s later |
| `Portal` (join) | `Joined(172.31.255.7)` (home in the hotspot's block) | `Save`, then `CloseAp` at once (no linger) |
| `Portal` (join) | One `Disconnected(15)` then `Joined` | `joined` (one disconnection does not end the attempt) |
| `Portal` (join) | Two `Disconnected(202)` | status `failed`, error `wrongPassword`; no `Save`; `ResumeStored` (fallback) |
| `Portal` (join) | Two `Disconnected(201)` | error `notFound` |
| `Portal` (join) | Associated, no address, 30 s | error `noAddress` |
| `Portal` (join) | No event for 30 s, never associated | error `failed` |
| `Portal` (join) | `request_join` while joining | `Err(JoinInProgress)` |
| `Portal` (join) | `request_join` after joined | `Err(AlreadyJoined)` |
| `Portal` (join) | Failed, then a new join succeeds | error cleared, `joined` |
| `Portal` (stored) | Fallback, `PhoneJoined` | `PauseStored`; `PhoneLeft` → `ResumeStored` |
| `Portal` (scan) | 25 records, duplicates, a hidden one, a non-UTF-8 one | 20 kept, one per SSID (strongest), sorted by signal then name, hidden and non-UTF-8 dropped |
| `Portal` (scan) | Signal buckets at -55, -56, -65, -75, -85, -86 dBm | 4, 3, 3, 2, 1, 0 |
| `Portal` (scan) | `request_scan` twice within 10 s | one `Scan` action; list kept |
| `Portal` (scan) | `request_scan` while joining | refused (no action), list kept |
| `Portal` (log) | `Debug` of the portal after a join with a known SSID and password | holds neither |
| `Portal` (log) | Every line of R1.7 and R6.2 the portal gives (open, phone joined and left, closed with each reason, saved, no DNS), after a join with a known SSID and password | the lines as written; neither the SSID nor the password in any |
| `Portal` (actions) | `Joined` (gives `save`), then `ResumeStored` and a second `Scan` before the firmware takes the actions | `save` still pending once; one `scan`; `resume` once |
| `Portal` (status) | `closesIn` and `windowLeft` while open at t=100 s; once joined at t=200 s | 500 and 500; 120 and 400 |
| `portal::routes` | `GET /api/v1/system/wifi` | 200, the status JSON with every field of R3.4 |
| `portal::routes` | `GET /api/v1/system/wifi/networks` and `?refresh=true` | 200 the list; `scanning` true after a refresh |
| `portal::routes` | `POST /api/v1/system/wifi` valid | 202, `joining` |
| `portal::routes` | POST with a 33-byte SSID, a 7-char password, a 64-char non-hex password, an extra field, no `ssid`, not JSON | 400 `Invalid field: ssid`, `Invalid field: password` (twice), `Unknown field: x`, `Missing field: ssid`, `Invalid JSON` |
| `portal::routes` | POST without `Content-Type: application/json`; a 2 KB body | 415; 413 |
| `portal::routes` | POST while joining / after joined | 409 `Join in progress` / 409 `Already joined` |
| `api` (setup reach) | `GET /api/v1/zones`, `POST /api/v1/auth/setup`, `POST /api/v1/system/factory-reset`, `GET /api/v1/backup`, with and without a valid token | 403 `Wi-Fi setup only`, nothing changed in the home |
| `api` (setup reach) | `GET /` and `GET /index.html` with `Host: 172.31.255.1` | 302 `Location: http://172.31.255.1/wifi.html` |
| `api` (setup reach) | `GET /hotspot-detect.html` with `Host: captive.apple.com`; `GET /generate_204` with `Host: connectivitycheck.gstatic.com` | 302 to the page |
| `api` (setup reach) | `GET /wifi.html` and an asset with `Host: 172.31.255.1` and with `Host: solite-ab12cd.lan` | 200, gzip |
| `api` (setup reach) | `GET /nothing-here` and `GET /favicon.ico` with the box's host | 404 |
| `api` (setup reach) | `POST /x` and `HEAD /` with `Host: example.com`; a `GET /` with no `Host` | 403 `Wi-Fi setup only`; 403; 302 (taken as the box's own host) |
| `api` (setup reach) | `handle_guarded` given a `Setup` request for `/api/v1/zones` | 403 `Wi-Fi setup only` |
| `api` (static) | `GET /wifi.html` under `Lan` and `Loopback` | 200, `Cache-Control: no-cache` |
| `ui-embed` | `dist/` with `wifi.html`; without it | both collected, `wifi.html` listed when present |
| `api` (setup reach) | The routes never take the home's lock: the status answered while a test holds the home's mutex | 200 within 100 ms |
| `api` (other reaches) | The three routes under `Lan` and `Loopback`, with a token | 404 `Not found`; without a token 401 (the gate first, unchanged) |
| `api` (other reaches) | Every existing route test of `crates/core/tests/` and `crates/host/tests/` | unchanged (they run under `Loopback`) |
| `portal::dns` | An A query for `captive.apple.com` | an answer with one A record 172.31.255.1, TTL 0, the same id and question |
| `portal::dns` | An AAAA query | NOERROR, no answer record |
| `portal::dns` | An MX query | NOERROR, no answer record |
| `portal::dns` | A response packet (QR set), opcode 2, two questions, a name of 256 bytes, a 600-byte packet, a packet cut in its question, a compression pointer in the question | `None` |
| `portal::sim` | The four networks, `Home-Test` + `solite-test`, a wrong password, `Far-Away`, a typed unknown name, `Cafe-Open` with no password | joined / wrongPassword after 3 s / notFound / notFound / joined |
| host (`--wifi-setup`) | `--wifi-setup` without `--serve` | refused, `--wifi-setup needs --serve` |
| host (`--wifi-setup`) | The 302, the page, the three routes, a join to `Home-Test` until `joined`, 403 on `/api/v1/zones` | as R7 (test with a 30 s timeout) |
| host (`--wifi-setup`) | `/ws` | closed with 4003 |
| host (no flag) | The three routes with a session | 404 |
| contract | `sowel_contract.rs` with the three routes in `portal::ROUTES` and the deviation rows | passes; removing a row fails it |
| UI `WifiSetupPage` | Load: the list from the mocked fetch, strongest first, lock icons, the name and "closes in" | rendered |
| UI `WifiSetupPage` | Pick a secured network, type a password, show/hide, Connect | POST body `{ssid, password}`, the joining state, the form disabled |
| UI `WifiSetupPage` | Pick the open network | no password field, "Open network, no password", POST with `""` |
| UI `WifiSetupPage` | "Other network": type a name | POST with the typed name |
| UI `WifiSetupPage` | Status `failed` `wrongPassword` / `notFound` / `noAddress` / `failed` | the matching sentence, the form again with the network kept |
| UI `WifiSetupPage` | Status `joined` with an address, `saved` true / false | the address, the "Open Solite" link to `http://<address>/`, the account sentence; the "could not keep" sentence when false |
| UI `WifiSetupPage` | Polls fail (fetch rejects) for less than 120 s after a join started | "Reconnecting to Solite-..."; keeps polling; no failure shown |
| UI `WifiSetupPage` | Polls fail for 120 s, or `closesIn` reaches 0 | the closed state with the name and `http://solite-ab12cd.lan/` |
| UI `WifiSetupPage` | In the closed state after failed polls, a poll every 10 s succeeds again with `open` | back to the form |
| UI `WifiSetupPage` | `closesIn` 420 then a second later | "closes in 7 min"; the count goes down between polls |
| UI `WifiSetupPage` | Joined with `windowLeft` 300 / 0 | "within 5 min"; the "unplug it" sentence |
| UI `WifiSetupPage` | Refresh: disabled while `scanning`, a new list after | as R5.3 |
| UI `WifiSetupPage` | `navigator.language` `fr-FR` / `en-US` / `de-DE` | French / English / English; no middle dot or em dash in either dictionary |
| UI `texts.ts` | Every key in both languages | equal key sets |
| UI budget | `npm run check:bundle` | main first load within 0.2 KB of before; `wifi.html` under 25 KB gzip |
| Firmware | (no tests: its logic is the core's) | the build passes; the box check |

## Validation

- [x] `sh scripts/validate.sh --changed` while developing, `--pre-merge` before the merge
- [ ] The radio image builds (it does: 3511 KB, 85 %, in the build report); its size line written in `spec.md` with the box check
- [ ] Agent review done (Opus `code-reviewer`), blocking findings fixed
- [ ] Demo on the Mac seen and approved by the user (`--wifi-setup`, the screenshots)
- [ ] The box check with the user present (D54), result in `spec.md`; until then the row says so
