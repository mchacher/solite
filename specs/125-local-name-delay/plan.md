# Plan 125

## Steps

- [x] Living spec: the announce says the box has no IPv6 address.
- Core: not applicable.
- Host: not applicable (the test lives in `crates/host/tests`).
- [x] Firmware: `vendor/mdns` (1.8.2 and the NSEC record, `SOLITE.md`), `component_dirs` in
  `firmware/Cargo.toml`.
- API, UI: not applicable.
- [x] Docs: architecture, decision D157, memory budget, specs index, roadmap.

## Test plan

| Scenario | Test in `crates/host/tests/mdns_nsec.rs` |
| --- | --- |
| A and AAAA questions on both names, IPv6 compiled in and out, multicast and one-shot: the A record and one NSEC | `an_address_question_on_either_name_is_told_there_is_no_ipv6` |
| ANY question on both names | `an_any_question_gets_one_nsec_with_the_address` |
| Service browsing: PTR, SRV, TXT as before, A and NSEC additional | `browsing_the_service_gets_the_same_records_and_the_nsec_beside_the_address` |
| The announcement after a probe | `an_announce_carries_the_nsec_once` |
| An IPv6 address, served or not, or on the other interface of the subnet: no NSEC | `a_box_with_an_ipv6_address_answers_it_without_nsec` |
| Wi-Fi and Ethernet up together: both IPv4 addresses, one NSEC | `a_box_on_two_links_gives_both_addresses_and_one_nsec` |
| No IPv4 address: no NSEC | `a_name_with_no_ipv4_address_is_not_said_to_have_one` |
| One host listed twice in a packet: one NSEC | `a_host_asked_for_twice_in_a_packet_gets_one_nsec` |
| A probe and a goodbye: none | `a_probe_and_a_goodbye_carry_no_nsec` |
| A full packet: whole records, within 1460 bytes | `a_full_packet_holds_whole_nsec_records_only` |

With the registry's `mdns.c` in place of the patched one, seven of the ten fail; the three that
expect no NSEC pass.

## The radio image's size

The radio image built on the Mac from this branch (2026-12-28, no release keys), as `esptool
elf2image` writes it: **3,329,680 bytes (3251 KB)**, 63 % of the 5 MB slot.

Before: the last CI run reads 3242 KB, another build (other commit, CI's machine), so the 9 KB
between the two is not this change's figure. The change's own share is measured on the component:
`mdns.c` compiled by the image's command gives 46,530 bytes of code and data from the registry's
source and 47,150 from the vendored one, **620 bytes more**.

## On the box, before the merge (not done)

With the image of this branch on the box, from a Mac on the box's network, on Wi-Fi:

1. `dns-sd -G v4v6 solite.local`: an IPv4 line, and an IPv6 line that says `No Such Record`, at once.
2. Empty the Mac's cache (`sudo dscacheutil -flushcache; sudo killall -HUP mDNSResponder`), or wait
   past the 120 s TTL, then
   `curl -so /dev/null -w '%{time_namelookup} %{time_starttransfer}\n' http://solite.local/`.
   Expected: the first byte within 0.3 s. Take several cold measures.
3. The same with the box's own name, `solite-<6 hex>.local`.

The component holds the answer to a question that is not a probe for 25 to 100 ms and sends what is
due at its 100 ms timer: a cold lookup can take more than 100 ms whatever this change does. The
figures of step 2 say whether it does.
