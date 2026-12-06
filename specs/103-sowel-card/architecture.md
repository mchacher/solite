# Architecture: Spec 103

## Overview

```
firmware accept() ──getsockname──► Reach::Lan { name, address }
                                          │
GET /system/sowel ─► api/sowel.rs status(home, request)
                       ├─ link (sowel.json, as before)
                       ├─ boxAddress ◄─ request.reach Lan.address + request.port
                       ├─ boxName    ◄─ request.reach Lan.name + ".local"
                       └─ connected  ◄─ home.live().sowel_connected()
                                          │
ui SowelCard ◄─ useSowel.fetch() (mount, 3 s while a code shows, 10 s while attached and visible)
```

## Data

- `Reach::Lan` gains `address: Option<Ipv4Addr>`: the local address of the request's socket
  (`lwip_getsockname` on `httpd_req_to_sockfd`, per request), converted by the core's
  `lan_address(IpAddr) -> Option<Ipv4Addr>` (IPv4 kept, IPv4-mapped read as IPv4, unspecified and
  true IPv6 `None`; unit-tested on the Mac). Not stored anywhere.
- `GET /system/sowel`'s `Status` gains `box_address: Option<String>`, `box_name: Option<String>`,
  `connected: bool` (camelCase in JSON).
- `LiveHub` gains `sowel_connected(&self) -> bool`: some client has `via_sowel`. No new state.
- UI: `SowelLink` gains `boxAddress`, `boxName`, `connected`.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/api/mod.rs` | `Reach::Lan { name, address }`; the `Host` rule ignores `address` |
| `crates/core/src/api/sowel.rs` | `status` takes the request: the three fields |
| `crates/core/src/live/mod.rs` | `sowel_connected()` |
| `crates/core/src/portal/routes.rs` | match on the new field (`..`) |
| `crates/core/tests/{lan_api,auth,portal,static_files}.rs` | `address: None` where they build a `Reach::Lan`; new tests in a `sowel_card.rs` or the existing `pairing_api.rs` |
| `crates/core/src/network.rs` | `lan_address(IpAddr) -> Option<Ipv4Addr>` and its unit tests |
| `firmware/src/http_server.rs` | the `address()` helper of `setup_reach` made a module function; each of the three `Reach::Lan` sites (142, 708, 1107) reads the request socket's local address and passes `lan_address(..)`; `live_ws.rs`, `script_phase.rs`: `address: None` |
| `crates/core/src/auth/presence.rs`, `crates/core/src/backup/restore.rs` | « Solite » in the user-facing messages (R5), their tests |
| `docs/decisions.md` | D132: the card's address from `GET /system/sowel` (replaces D125's `window.location.origin` sentence) |
| `ui/src/api/sowel.ts`, `ui/src/store/useSowel.ts` | the new fields; the 10 s re-read while attached |
| `ui/src/components/settings/SowelCard.tsx` | the card of R3 and R4 |
| `ui/src/lib/copy.ts` (new) | `copyText(text, element)`: Clipboard API, else selection + `execCommand("copy")`, else leave selected |
| `ui/src/i18n/messages.ts`, `ui/src/wifi/texts.ts` | the card's texts; « Solite » for « boîtier » / « box » |
| `docs/living-spec/README.md` | the delta |

## Reused

- `setup_reach`'s `address()` in `firmware/src/http_server.rs` (reads a socket's local or peer
  address as a raw `IpAddr`); the IPv4-mapped reading follows `portal::reach_of`'s.
- The pills of `ResourcesCard.tsx` (`rounded-full text-caption font-semibold`, the tone maps), the
  `BUTTON_PRIMARY` / `BUTTON_SECONDARY` and `Modal` of `ui/src/components/ui/Modal.tsx`, the
  progress bar of `ResourcesCard.tsx` (`h-2 rounded-full bg-border-light`).
- Sowel's tokens only (`text-success`, `bg-warning-bg`, `text-error`, `font-mono`...), no raw
  colour (`docs/design-system.md`).
