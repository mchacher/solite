# Plan: Spec 109

## Steps

- [x] 1. Living spec, hardware.md, D138
- [x] 2. Core: choice inputs (cable), the lost-cable rule (pure logic, tested)
- [x] 3. Firmware: Ethernet adapter (power, cable test, DHCP, events), shared event loop, Wi-Fi handler filter, mDNS alias, sdkconfig
- [x] 4. API/interface: active link and speed
- [x] 5. Tests, validate, review
- [x] 6. Box pass with the user

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core network | `auto` + cable / no cable; `ethernet` + no cable; `wifi` + cable | Ethernet / Wi-Fi / Ethernet waiting / Wi-Fi |
| core network | Lost cable 59 s, then back | No restart |
| core network | Lost cable 60 s, `auto`, Wi-Fi settings | Restart asked |
| core network | Lost cable 60 s, `auto`, no Wi-Fi settings; or `ethernet` | Waits |
| core mDNS names | Alias taken by another | Dropped, own name kept (logic in the core if it fits; else box) |
| API/UI | Status on Ethernet | `link: "ethernet"`, speed shown, French and English |
| box | Cable in, auto | Ethernet, address, names resolve, interface over the cable, RAM measured |
| box | Cable out 60 s | Restart on Wi-Fi |
| box | First install by cable | No hotspot, account, `solite.local` |

## Validation

- [x] Validate command green
- [x] Agent review done, blocking findings fixed
- [x] Box pass done, result in the spec
