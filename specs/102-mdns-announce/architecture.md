# Architecture: Spec 102

## Overview

```
Wi-Fi got an address  ──►  wifi::run (the serving loop)
server started        ──►    mdns::start(name, attached)         ESP-IDF mdns component
                                                                  (its task, lwIP multicast)
every 2 s, the loop   ──►    home.sowel_link().is_some() read under the lock, compared with
                             what was announced; changed ──► mdns::set_attached(bool)
                                                                  TXT attached=1|0
```

The core knows nothing of it (it never touches hardware, D1): the firmware's serving loop, which
already wakes on the Wi-Fi events and on its timers, wakes every 2 s once the announce runs, reads
the link's state from the home (one short lock) and sets the TXT item again when it changed. No
flag, no channel: the state is the home's, and 2 s is well within the 10 s Sowel's form reads it.

## Data

| Name | Where | What |
| ---- | ----- | ---- |
| host name, instance | ESP-IDF mdns | the box's name, `solite-<6 hex>` |
| service | ESP-IDF mdns | `_solite._tcp`, port 80 |
| TXT `name`, `version`, `attached` | ESP-IDF mdns | the box's name, `solite_core::VERSION`, `1`/`0` |
| the announce | `firmware/src/mdns.rs`, a `Mutex<Option<EspMdns>>` | the component's handle, for the whole run once started |

## Files changed

| File | Change |
| ---- | ------ |
| `firmware/Cargo.toml` | `[[package.metadata.esp-idf-sys.extra_components]]` `espressif/mdns` (every image builds the component; only the radio image calls it) |
| `firmware/src/mdns.rs` | new: start, set the TXT; radio feature only |
| `firmware/src/main.rs` | `mod mdns` |
| `firmware/src/wifi.rs` | start the announce once the address and the server are there; the 2 s poll of the link's state |
| `firmware/sdkconfig.radio.defaults` | the component's task and allocations in PSRAM |
| `docs/living-spec/README.md`, `docs/memory-budget.md`, `docs/architecture.md`, `docs/specs-index.md`, `docs/roadmap.html` | the delta, the flash and RAM figures, the firmware row, the index row, the user's roadmap row |
