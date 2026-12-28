# Architecture 125

## Why the box was silent

`_mdns_create_answer_from_hostname` lists an A and an AAAA answer for a host name.
`_mdns_append_answer` writes nothing for AAAA when the netif has no IPv6 address (or the delegated
host has none in its list), and the component writes no NSEC. The A record leaves alone, and macOS
waits for the other family.

## The change

In the vendored `vendor/mdns/mdns.c`:

- `_mdns_append_type` knows the NSEC type.
- `_mdns_append_nsec_record`: the name, type 47, class IN with the cache-flush bit of the answer it
  replaces, the A record's TTL (120 s), then the same name, window 0, length 1, bitmap `0x40`. It
  checks the room first: the whole record or nothing.
- `_mdns_host_is_ipv4_only`: the box's own name asks the netif (and the other netif of the same
  subnet, whose addresses the component gives too); a delegated name asks its address list. True
  only with an IPv4 address and no IPv6 one. An IPv6 address the component does not serve counts.
- `_mdns_append_nsec_answer`: for an AAAA answer that is not a goodbye, once per host and packet.
- `_mdns_dispatch_tx_packet` calls it in the answers and the additional loops, when the answer gave
  no record. Not in the servers loop (a probe's proposed records, and the addresses an announcement
  carries there).

So the NSEC goes wherever the component lists an AAAA answer: answers to questions (address, ANY,
service browsing) and the announcement that follows a probe.

## The build

`firmware/Cargo.toml` takes `vendor/mdns` by `component_dirs` in place of the registry's
`remote_component`. The component is then named `mdns`, which `esp-idf-sys` and `esp-idf-svc` accept
as well as `espressif__mdns`. `firmware/components_esp32.lock` no longer names it.
`scripts/scope.sh` already counts `vendor/*` as critical. The dependency audit reads the Rust and
npm trees only: nothing there knows a C component.

## The test

`crates/host/tests/mdns_nsec.rs` compiles `mdns_nsec/harness.c` (which includes `mdns.c`) with `cc`,
under AddressSanitizer and UBSan, with IPv6 compiled in and out. `mdns_nsec/stubs.h` stands for the
ESP-IDF headers. A query goes through `mdns_parse_packet`; the packet sent is printed and decoded in
Rust. The `rust` group of the CI runs it.

## Sowel

No type, field or route of Sowel's API.
