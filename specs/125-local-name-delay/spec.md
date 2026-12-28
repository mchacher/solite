# Spec 125: `solite.local` opens at once

Issue #204.

## Why

A page opened by `http://solite.local` or `http://solite-xxxxxx.local` waits about 5 s on macOS before
its first byte. The Mac asks the name's IPv4 and IPv6 addresses. The box gives the IPv4 one and says
nothing of the IPv6 one, which it does not have, so the Mac waits for it. ESP-IDF's `mdns` component
(1.8.2) never says "no such address": it writes no NSEC record (RFC 6762, section 6.1).

## What

- R1. When the box answers a question on one of its names (its own and the `solite.local` alias) and
  has no IPv6 address for it, the answer carries an NSEC record that says the name has an IPv4
  address only.
- R2. A box that has an IPv6 address answers it as before for its own name, with no NSEC record. The
  alias is announced for the IPv4 address only, so it says so in any case.
- R3. A probe's proposed records and a goodbye carry no NSEC record.
- R4. Nothing else of the announce changes: `_solite._tcp`, its TXT items, the alias.

## How

The component is vendored in `vendor/mdns` (Apache-2.0), at 1.8.2, with this one change; `SOLITE.md`
there says what differs. When Espressif writes the record itself, the copy goes away.

## Out of scope

- Announcing an IPv6 address: Macs would then try it first, and the HTTP server answers IPv4 only.
- The names Sowel resolves: it asks IPv4 only since its #1658.

## Living spec delta

- The announce: the box says it has no IPv6 address, so that a page opened by its name starts at once.

## Acceptance criteria

- [x] A native test of the patched component: a question on each name, for either address, gets an
      answer that holds the A record and an NSEC record a reader decodes (type A alone).
- [x] With an IPv6 address: no NSEC record. A probe and a goodbye: none either.
- [x] The radio image fits its slot; its size before and after is in the plan.
- [ ] On the box, from a Mac on its network, `curl http://solite.local/` no longer waits 5 s: the first
      byte comes within 300 ms on Wi-Fi, over several cold tries. The issue asked 100 ms; the
      component itself holds an answer up to about 200 ms, unchanged here. Measured on the box
      before the merge, by the user's session.
