# Architecture: Spec 109

## Overview

```
boot (radio image): GPIO5 high → EMAC (IP101, RMII, clock in GPIO0) → link within 5 s? = cable
core network::choose(setting, cable) → Ethernet | Wi-Fi
  Ethernet: EspEth + netif (DHCP, host name), shared EspSystemEventLoop, mDNS on it, lost-cable timer (core rule)
  Wi-Fi: Ethernet stopped and freed, GPIO5 low, then today's Wi-Fi (handler filters by netif)
mDNS: solite-xxxxxx.local + alias solite.local (dropped on conflict)
```

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/network.rs` | cable input in the choice, the lost-cable rule |
| `firmware/src/ethernet.rs` (new; from the probe of branch spike/eth-probe), `firmware/src/main.rs`, `firmware/src/wifi.rs`, `firmware/src/mdns.rs` | adapter, start order, shared loop, handler filter, alias |
| `firmware/sdkconfig.radio.defaults` | Ethernet options |
| API status route and its UI card(s) | link and speed |
| tests, docs (living spec, hardware.md, memory-budget.md, D138) | |

## Reused

The probe (`spike/eth-probe`: `firmware/src/eth_probe.rs`, `firmware/sdkconfig.eth-probe.defaults`);
the Wi-Fi start and its events; spec 102's mDNS.
