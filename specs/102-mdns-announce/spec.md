# Spec 102: The box announces itself on the network (increment 110b)

A proposal built in autonomy on 2026-12-05, for the user's approval: spec 110's R4, the last and
optional increment of the link with Sowel, "decided on a measure". The code and the flash measure
are in this change; the runtime measure on the box (the internal RAM's lowest figure with the
announce running) is the user's go/no-go, taken at the next box session.

## Context

Sowel's attach form (its spec 230, slice E, built on Sowel's branch `feat/230-solite-annexes`)
lists the boxes it hears on the network and fills the address itself; until a box announces
itself, the form only takes an address typed from the box's card (spec 100 R2). Sowel reads a
fixed contract, written in its `specs/230-solite-annexes/night-notes.md` ("For the box's 110b")
and `src/annexes/annex-discovery.ts`: service `_solite._tcp`, SRV on the box's port 80 and its
host name, A record, TXT `name`, `version`, `attached` (`1`/`0` or `true`/`false`, keys read in
any case, all optional), the TXT updated at attach and detach, a goodbye when the announce stops.

Spec 064's R5 and spec 110's R4 left mDNS out until measured: ESP-IDF's `mdns` is a managed
component (the component registry, fetched at build), and its flash, its internal RAM and its
place against the engine's ceiling were unknown. This spec builds it and measures what a build
can measure.

## Goals

1. From a computer of the network, the box is listed under `_solite._tcp` with its name, its
   version and whether it is attached; `solite-<6 hex>.local` resolves to it.
2. Sowel's attach form lists the box without an address typed.
3. The attached flag follows the box's own state within seconds.
4. The cost is measured: the flash at build, the internal RAM on the box.

## Out of scope

- IPv6 (Sowel ignores AAAA), a second service type, DNS-SD on the Mac's host program through a
  crate (the host serves on a port the `Host` rule and Sowel's loopback filter would refuse: Sowel
  ignores loopback announces, so a Mac announce would not reach a Sowel on the same Mac; a Sowel
  on another machine is tested with the box).
- Sowel's own discovery code (its spec 230-E).
- The box's name changing (it is the radio address's, fixed for the box's life).

## Requirements

### R1: the service

The radio image announces, once the Wi-Fi has an address and the server has started, the mDNS
service `_solite._tcp` on port 80 through ESP-IDF's `mdns` component:

- host name: the box's name (`solite-<6 hex>`, the DHCP host name of spec 023), so
  `solite-<6 hex>.local` resolves to the box's address (A record);
- instance name: the box's name;
- TXT: `name=<the box's name>`, `version=<the running version>`, `attached=1` or `attached=0`.

### R2: the attached flag follows the link

The serving loop reads the link's state (the home's, the one `GET /api/v1/system/sowel` answers)
every 2 s once the announce runs and sets the TXT `attached` item again when it changed: an
attach or a detach is announced within 2 s, well within the 10 s Sowel's form reads it. The
announce starts with the state at that moment.

### R3: nothing stops for it

A failure of the announce is one logged line, `mdns: <what failed>, tried again every <n> s`;
the box serves as before. A start that fails (no memory for the component's task, for one) is
tried again every 60 s, a TXT that cannot be set at the next 2 s poll, silently after the first
line. The announce never holds the home's lock while it talks to the network: the state is read
under the lock, the call made outside it. The component's task (4 KB of stack) and its records
are in PSRAM (`sdkconfig.radio.defaults`): the task never touches the flash (D59), and the
internal RAM is what the box's measure is about.

### R4: the measure

- **At build** (in this change): the radio image's application size with and without the
  component, written in `docs/memory-budget.md` ("Flash: the radio image's size").
- **On the box** (the user's go/no-go, at the next box session): the `heap:` line's internal RAM
  minimum with the announce running, against spec 045's figure of the same image without it, and
  the engine's `load:` line unchanged. The component's own task and buffers are internal RAM (it
  is lwIP's client); ESP-IDF's documentation gives its task 4 KB of stack and a few hundred bytes
  per record.
- **The decision**: if the internal RAM's lowest figure falls under the 64 KB floor (D23) with
  the announce, the announce is dropped (the component left out of the build) and the card's
  address stays the way (spec 100 R2). Recorded in `docs/decisions.md` when the box has answered.

## Decided in autonomy

The user is away: each choice below is recorded; the demo and the measure confirm it.

1. **The link's state is polled, not pushed.** The serving loop reads `sowel_link().is_some()`
   every 2 s once the announce runs, instead of a flag set by the API's worker or a listener on
   the hub: no new channel, no new static, one short lock; 2 s is a fifth of what Sowel's form
   waits for.
2. **The component is in every image's build** (`[[package.metadata.esp-idf-sys.extra_components]]`
   is not feature-gated): only the radio image calls it (`src/mdns.rs` is `radio` only); the
   other images link nothing of it they do not reference. Gating the metadata by an environment
   variable in `validate.sh` was the alternative, one more moving part for test images.
3. **Pinned to the minor `1.8`** of `espressif/mdns`, as ESP-IDF's own version is pinned: a
   component upgrade is a decision.
4. **No announce from the Mac's host program**: Sowel ignores loopback announces (its night
   notes, slice E), so a Sowel on the same Mac would not list it; a crate for it would be a new
   dependency for a case the box covers.
5. **The flash figure**: the radio image went from 3,593,376 to 3,623,264 bytes (+29,888 bytes,
   29 KB; 85 % to 86 % of the 4 MB slot, above the 75 % the size line warns about already before
   this spec). The runtime figures are the box's.

## Living spec delta

### docs/living-spec/README.md

- "Attaches to Sowel": the bullet "mDNS is not announced" → the announce as R1 to R3 say it.
- "Serves Sowel's API from the box": one sentence, the host name resolves as `solite-<6 hex>.local`.

### No longer true

- `docs/living-spec/README.md`, "mDNS is not announced: the card shows the address to type in
  Sowel with the code." → the announce; the card keeps the address (both ways work).
- Searched: `mDNS`, `mdns`, `.local`, `announce`, `_solite` in `docs/`, `README.md`, `CLAUDE.md`,
  `.claude/`: nothing else.

## Acceptance criteria

- [ ] The radio image builds with the component; `sh scripts/validate.sh --pre-merge` green.
- [ ] The flash figure with and without the component is in `docs/memory-budget.md`.
- [ ] On the box (next session): `dns-sd -B _solite._tcp` on the Mac lists the box with its TXT;
      `dns-sd -L <name> _solite._tcp` shows `name`, `version`, `attached`; attach then detach
      from Sowel's form or `curl`, the TXT follows; `ping solite-<6 hex>.local` answers.
- [ ] On the box: the `heap:` internal RAM minimum with the announce, written in the budget, and
      the user's go/no-go in `docs/decisions.md`.

## Edge cases

- **No Wi-Fi**: nothing announces (the component is started on the first address).
- **The address changes** (a new lease): the component follows the interface's events itself.
- **Attached at boot**: the TXT says `attached=1` from the first announce (the state is read when
  the server starts).
- **Safe mode**: the server runs, so the announce runs too; a Sowel sees the box and may attach
  (spec 110's review, D129).
- **The bare safe mode** (no home): the announce runs with `attached=0`.
- **A version with more than 32 characters**: Sowel cuts it; the box's are short (`0.12.0`).
- **A restart or a power cut**: no goodbye is sent (the component is not freed on the way down);
  Sowel drops the box from its list a minute after it was last heard, and the box announces
  itself again when it is back.
- **Spec 110's R4 said "the measure first, then the build"**: the order is amended here, as the
  user asked for the build in autonomy; the flash is measured at build, the internal RAM on the
  box is the go/no-go before any merge.

## Sowel contract

No API name: an mDNS service is not Sowel's API (spec 110). The TXT keys are the contract Sowel's
`src/annexes/annex-discovery.ts` reads (`name`, `version`, `attached` as `1`/`0`).

## How the user will check it

The box's run above, at the next box session (the firmware is built here, never flashed: D6). On
the Mac, nothing announces (out of scope); the Mac is the listener (`dns-sd`).
