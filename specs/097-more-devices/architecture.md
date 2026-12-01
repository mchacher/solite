# Architecture: Spec 097

## Overview

```
radio frame ──► coordinator::on_zcl ──► measures (generic decode, unchanged)
                     │                   + lumi::measures (Basic 0xFF01 / 0xFCC0 0x00F7 → voltage)
                     │                   + hidden kinds: luminosity_raw, clicks, multistate
                     ▼
             MeasureEvent (radio's reading, what --listen prints)
                     │
                     ▼
devices::registry::measures_with ──► known::read(entry, measures)  (the model's reading, R3, R5-R7)
                     │                     only when the device has a table entry
                     ▼
             generic application of the measures to the device's data (unchanged)

pairing: on_basic_answer(model) ──► known::find(model) ──► Setup { setup: none | code, endpoint }
registry::identified(model)     ──► known::find(model) ──► data/orders of `given`, entry index kept
engine loop (≤ 1/s)             ──► registry::expire_motion(now, updated)  (R7's 90 s)
```

The table is the only place that knows models. The radio reads frames (and the Lumi structure,
which any Lumi device may send); the registry, which knows each device's model, applies the
model's reading before the generic one. The coordinator uses the table only during pairing, where
it has the model from the Basic read.

## Data

| Name | Type | Where | Bound |
| --- | --- | --- | --- |
| `KNOWN` | `[Known; 9]`, `const` | `crates/core/src/devices/known.rs`, flash | 9 entries, 12 model ids, about 1 KB |
| `Known` | `{ ids: &'static [&'static str], z2m: &'static str, given: &'static [u16], zone: Option<u16>, setup: KnownSetup, endpoint: Option<u8>, battery_mv: Option<(u16, u16)>, reading: Reading }` | same | — |
| `KnownSetup` | `Generic`, `None`, `Code { cluster: u16, code: u16 }` | same | — |
| `Reading` | `Plain`, `EwelinkButton`, `LumiContact`, `LumiMotion`, `LumiButton` | same | — |
| `DeviceWithDetails::known` | `Option<u8>`, the entry's index, not serialized | `devices/model.rs`, RAM | 1 byte per device (64 devices: 64 B; with padding at most 8 B each) |
| `Setup::known` | `Option<u8>` | `radio/coordinator.rs`, during pairing only | one per device being set up (≤ 32) |
| `Action::Named(&'static str)` | new variant | `radio/zcl.rs` | a static text of the table |
| measure kinds `luminosity_raw`, `clicks`, `multistate` | `&'static str` | `radio/measures.rs` | hidden in `MeasureEvent::lines` (as `battery_low`) |

`given` holds cluster numbers, and `measures::REMOTE_ACTION` (0xFFFF) for `action`. The data and
orders come from the catalog (`data_for_cluster`, `orders_for_cluster`, `data_for_zone_type`):
no new data spec, no new text in `catalog::shared`'s list. Nothing new is stored on disk: the
entry index is recomputed from `model` at load and at identification. The motion timeout uses the
data's `lastUpdated` (no timer kept). Memory: no growth with devices beyond the byte per device;
no growth with events or history.

Flash: the table (about 1 KB) and the code (the Lumi reader, the readings, the setup options;
estimated 6 to 10 KB). The box image is at 82 % of its 4096 KB slot (spec 095 shrinks it); the
acceptance criterion caps this spec's growth at 16 KB, read from `validate.sh`'s size line.

## The model's reading (`known::read`)

`fn read(entry: &Known, measures: &[Measure]) -> Vec<Measure>` (at most `MAX_MEASURES_PER_FRAME`
plus one), pure, tested on its own. Per entry:

- `battery_mv: Some((min, max))`: a `battery` measure is dropped; a `voltage` measure (a battery's:
  `device_value` in mV) is kept and a `battery` measure is added,
  `round((clamp(mV) - min) / (max - min) * 100)`.
- `EwelinkButton`: `Action(Toggle)` → `Named("single")`, `On` → `"double"`, `Off` → `"long"`.
- `LumiContact`: `light_state b` → `alarm b` (the registry's zone path makes `contact = !alarm`),
  only when the device has a `contact` data (`read` takes the device's data keys, or the registry
  passes a flag); otherwise `light_state` is passed on unchanged (a door sensor paired before).
- `LumiMotion`: `motion false` dropped; `luminosity` dropped; `luminosity_raw v` → `luminosity v`
  (lux) plus `motion true` (once per frame).
- `LumiButton`: `light_state true` → action `single`; `light_state false` dropped; `clicks n` →
  `single`..`quadruple` for 1..4, else dropped; `multistate v` → `hold` 0, `single` 1, `double` 2,
  `triple` 3, `release` 255, else dropped.
- Every other measure is passed on unchanged; hidden kinds left over are ignored by the registry
  (no key in `key_for_measure`).

For a device with no entry, `read` is not called: the event's measures are applied as today.

## The Lumi structure (`radio/lumi.rs`)

`fn measures(cluster: u16, frame: &[u8]) -> Vec<Measure>`: parses the ZCL header (any frame
control; a manufacturer code, when present, must be 0x115F), command Report Attributes (0x0A),
records until the frame ends; for `(0x0000, 0xFF01, 0x42)`, `(0x0000, 0x00F7, 0x41)` and
`(0xFCC0, 0x00F7, 0x41)` it walks
the structure: `tag (1 byte), type (1 byte), value (size by type: zcl's fixed sizes, made
`pub(crate)`)`; tag 0x01 type 0x21 → `voltage` (V = mV / 1000, `device_value` mV) when 1..=5000.
A record of any other attribute is skipped by its type (a string by its length byte); an unknown
size ends the reading. Called from `on_zcl` for clusters 0x0000 and 0xFCC0, before the generic
parse; a frame that gives no measure goes on as today (the generic parse refuses a
manufacturer-specific frame, so nothing else changes for other manufacturers).

## Radio additions (`radio/measures.rs`, `radio/zcl.rs`)

- `decode` keeps its signature (`Option<Measure>`, one measure per attribute; its existing tests are
  unchanged): `(0x0006, 0x8000, uint8)` gives `clicks`, `(0x0012, 0x0055, uint16)` gives
  `multistate`. The raw illuminance is not `decode`'s: `from_records` appends, after the measures of
  a cluster 0x0400 frame, a `luminosity_raw` measure (the MeasuredValue as is) for each valid
  MeasuredValue record. `device_value` is not used for it (the registry stores `device_value` when
  set). A frame may now carry two measures for one illuminance attribute; still at most
  `MAX_MEASURES_PER_FRAME`.
- `MeasureEvent::lines` leaves out `luminosity_raw`, `clicks`, `multistate` (as `battery_low`).
- `zcl::text` (used by `parse_read_attributes_response`): besides the trailing NULs it already
  drops, leading and trailing ASCII spaces are removed; empty → `None` (R2).
- `Action::Named(&'static str)`: `name()` gives the text; `Display` prints it.
- `configure_reporting_request` gains an optional manufacturer code (frame control 0x04 and the two
  code bytes); the existing callers pass `None` (same bytes as today).

## Coordinator (`radio/coordinator.rs`)

- `on_basic_answer`: `known::find(model)` (on the cleaned text); the index is kept in the device's
  pairing entry and in its `Setup`. With `endpoint: Some(e)` and `e` in `device.endpoints`, `e` is
  moved first (so `main_endpoint()` is `e`) before the descriptor request.
- `on_descriptor`: with `setup: None`, `todo` is left empty (no Bind, no Configure Reporting, no
  remote binding); `setup.ias` stays as the descriptor says, so the enrollment runs.
- `drive_setup`: the Configure Reporting of the cluster named by `Code { cluster, code }` carries the
  code.
- The `reporting:` line of a `setup: None` device: `reporting: <address> none (the device reports by
  itself)`, then the enrollment's part.
- Retries (`Setup::retrying`) keep the index of the pairing entry.

## Registry (`devices/registry.rs`)

- `identified`: after `ensure`, `known = known::find(model)`; with `given`/`zone`, the data and
  orders are added as `reporting_configured` and `zone_enrolled` add them (same helpers, sorted,
  `shrink_to_fit`).
- Load (`devices.json` read): `known` set from each device's `model`.
- `measures_with`: when `known` is set, the event's measures go through `known::read` first.
- `set_route`: a device whose entry has `endpoint: Some(e)` keeps `e` as its route's endpoint (as a
  multi-output relay keeps its main endpoint).
- `expire_motion(now, updated) -> bool`: for each device whose entry reads `LumiMotion`, an
  `occupancy` true with `lastUpdated` older than 90 000 ms, or with no `lastUpdated`, is set false
  (same `set_value`, `states` flag, `updated` callback as a measure); a `lastUpdated` after `now`
  is left (`saturating_sub`). True when something changed.

## Engine (`engine/mod.rs`)

Beside `refresh_status`, at most once a second (the loop's monotonic clock), `expire_motion` with
the callback the measures use (the home's events: `device.data.updated`, the recipes' events, the
live socket); a change triggers `recompute` as a measure does.

## Simulator (`crates/sim`)

New kinds (`devices.rs` `Kind`, `scenario.rs` names and allowed report fields), each with the
identity and clusters of the real device and the frames it sends:

| Kind | Identity (manufacturer / model) | Inputs (outputs) | Sends |
| --- | --- | --- | --- |
| `lumi-weather` | `LUMI` / `lumi.weather` | 0x0000, 0x0003, 0xFFFF, 0x0402, 0x0403, 0x0405 | `temperature`, `humidity`, `pressure` as standard reports, frame control 0x18; `battery` (mV) as the Lumi structure on Basic 0xFF01, frame control 0x1C, code 0x115F; sleepy; answers a Bind or Configure Reporting with UNSUPPORTED (counted, so a test can say none was sent) |
| `lumi-contact` | `LUMI` / `lumi.sensor_magnet.aq2` | 0x0000, 0x0003, 0xFFFF, 0x0006 (0x0000, 0x0004, 0xFFFF) | `contact`: On/Off attribute report, 0 closed, 1 open; `battery` as above |
| `lumi-motion` | `LUMI` / `lumi.sensor_motion.aq2` | 0x0000, 0x0001, 0x0003, 0xFFFF, 0x0400, 0x0406 | `motion`: Occupancy report bit 1 only (never 0), then an Illuminance report (`illuminance`, lux as raw); `battery` as above |
| `lumi-leak` | `LUMI` / `lumi.sensor_wleak.aq1` | 0x0000, 0x0001, 0x0003, 0x0500 (zone 0x002A) | `water_leak`: Zone Status Change Notification; `battery` as above; the existing "stays unenrolled" option applies |
| `lumi-button` | `LUMI` / `lumi.sensor_switch.aq2` (or `lumi.remote.b1acn01` given as model) | aq2: 0x0000, 0xFFFF, 0x0006; b1acn01: 0x0000, 0x0003, 0x0012 | `action`: aq2 `single` (On/Off 0x0000 true), `double`..`quadruple` (0x8000 count); b1acn01 Multistate PresentValue for `single`, `double`, `triple`, `hold`, `release`; `battery` as above |
| `radiator-valve` | `Schneider Electric` / `iTRV` | 0x0000, 0x0001, 0x0003, 0x0020, 0x0201 | the thermostat kind's frames and writes; `battery` as a Power Configuration voltage report (0x0020, 100 mV), refusing 0x0021 in its Configure Reporting |
| `odace-dimmer` | `Schneider Electric` / `NHPB/UNIDIM/1` | endpoints 21 (0x0000, 0x0003; outputs 0x0006, 0x0008) listed first, then 3 (the dimmer's clusters) | the dimmer kind's answers, on endpoint 3 |
| `legrand-shutter` | `Legrand` / ` Shutter switch with neutral` + 3 NULs | the shutter kind's | the shutter kind's moves; refuses a Window Covering Configure Reporting without Legrand's code 0x1021 (UNSUPPORTED_ATTRIBUTE), accepts it with the code |

The generic devices of the list use existing kinds with the scenario's `manufacturer` and `model`
(the model text may hold `\u0000`, at most 32 characters): `temperature-humidity` (eWeLink TH01),
`motion` (eWeLink MS01), `contact` (eWeLink DS01), `relay` (SONOFF ZBMINIL2, SONOFF S26R2ZB,
Schneider Electric NHPB/SWITCH/1), `plug` (Schneider Electric SMARTPLUG/1, Legrand ` Connected
outlet` + 14 NULs), `dimmer` (Legrand ` Dimmer switch w/o neutral` + 5 NULs), `button` (eWeLink
WB01). `scenarios/brands.json` holds all eighteen and their events.

The Lumi frames of the simulator are built by one helper (`lumi_struct(voltage_mv, extra tags)`)
that writes the tags a real `lumi.weather` sends (0x01 voltage, 0x04, 0x05, 0x06, 0x0A, 0x64
temperature, 0x65 humidity, 0x66 pressure), so the reader is tested on a realistic structure, not
only on tag 0x01.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/devices/known.rs` | new: `KNOWN`, `Known`, `find`, `read`, the voltage-to-percentage rule |
| `crates/core/src/devices/mod.rs` | `mod known`, exports |
| `crates/core/src/devices/model.rs` | `DeviceWithDetails::known` (not serialized) |
| `crates/core/src/devices/registry.rs` | `identified` gives the table's data; load sets `known`; `measures_with` reads through the model; `set_route` pin; `expire_motion` |
| `crates/core/src/radio/lumi.rs` | new: the Lumi structure reader |
| `crates/core/src/radio/mod.rs` | `mod lumi` |
| `crates/core/src/radio/measures.rs` | `luminosity_raw`, `clicks`, `multistate`; module comment |
| `crates/core/src/radio/zcl.rs` | text cleaning; `Action::Named`; `fixed_size` `pub(crate)`; manufacturer code in `configure_reporting_request` |
| `crates/core/src/radio/coordinator.rs` | table at `on_basic_answer`, setup none, endpoint first, code, line, hidden kinds in `lines`, Lumi reader in `on_zcl` |
| `crates/core/src/engine/mod.rs` | `expire_motion` once a second |
| `crates/sim/src/devices.rs`, `crates/sim/src/scenario.rs` | the eight kinds, the Lumi frames, the refusals and counters |
| `scenarios/brands.json` | new scenario |
| `crates/core/tests/known_devices.rs` | new: table, reading, voltage rule, Lumi reader, cleaning |
| `crates/core/tests/coordinator.rs`, `crates/core/tests/devices.rs`, `crates/core/tests/engine.rs` | the pairing, registry and engine scenarios of the test plan |
| `crates/sim/tests/devices.rs`, `crates/sim/tests/scenario.rs` | the new kinds and scenario fields |
| `crates/host/tests/sim.rs` | `brands.json` end to end |
| `docs/living-spec/README.md`, `docs/architecture.md`, `docs/decisions.md` (D122) | the delta |

## Reused (Phase 1.3)

- `reporting_configured` / `zone_enrolled` helpers (`add_data`, `add_order`, `sorted`) for the
  table's `given`.
- The zone path of `measures_with` (`alarm` → `contact = !alarm`) for the door sensor.
- The `battery_low` precedent for measures hidden from `--listen`.
- Spec 093's route pin for a multi-output relay, for the Odace dimmer's endpoint.
- Spec 049's remote `action` data and the `Action` names, for the buttons.
- The simulator's identity override (`manufacturer`, `model`) and the existing kinds for the generic
  devices; `zone_stays_unenrolled`; spec 093's extra endpoints for the Odace dimmer.
