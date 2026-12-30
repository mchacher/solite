# Vendored ESP-IDF `mdns` component 1.8.2 (Solite, spec 125)

`espressif/mdns` 1.8.2 as published on the ESP component registry (Apache-2.0: `LICENSE`;
`espressif/esp-protocols`, commit `e9d7350219dfb5e39eb56e5ef60c094190888c55`), with one change, in
`mdns.c`:

- **NSEC, "no IPv6 address"** (RFC 6762, section 6.1). The component writes no negative answer: to
  a question about a host name it gives the A record and, with no IPv6 address, nothing about AAAA,
  so that macOS waits about 5 s before it opens `solite.local`. When an AAAA answer that is not a
  goodbye gives no record, and the host has an IPv4 address and no IPv6 address at all, an NSEC
  record takes its place: the name, the A record's TTL and cache-flush bit, the bitmap with type A
  alone. It goes in the answers and the additional records, never in the authority section (a
  probe's proposed records), at most once per host in a packet, and whole or not at all.

The added code is `_mdns_append_nsec_record` and the four functions after it, the NSEC type in
`_mdns_append_type`, and two calls in `_mdns_dispatch_tx_packet`; each is marked `Solite`.

The component answers an ANY question with the box's own addresses whichever of its names is asked;
that is unchanged, and the NSEC follows the address given.

Dropped, not needed to build: the examples, the tests, `CHANGELOG.md`, `mem_prefix_script.py`,
`.cz.yaml`, and the registry's `CHECKSUMS.json` and `.component_hash`.

**After an edit here, on a computer that has built the firmware before**: `touch
firmware/sdkconfig.radio.defaults firmware/sdkconfig.defaults`. Cargo does not watch this directory
(`esp-idf-sys` declares the sdkconfig files only), and would link the former code again. A fresh
checkout, as the CI's and the release's, builds it all.

`firmware/Cargo.toml` takes this directory as a component (`component_dirs`). The test is
`crates/host/tests/mdns_nsec.rs`, which compiles `mdns.c` on the computer with stubs for ESP-IDF.
