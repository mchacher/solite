# Architecture: Spec 093

## Overview

```
Active_EP_rsp ──► Device.endpoints: main (first listed) + others in 1..=8 (≤ 7)
                     │
Simple_Desc main ──► todo: (main, cluster)…                         (as today)
   main lists On/Off in and main in 1..=8 and others non-empty?
     no  ──► binds as today (one request, today's frames)
     yes ──► Simple_Desc of each other (timeout / error / busy: endpoint dropped, setup goes on)
             outputs = main + others with On/Off in (≤ MAX_OUTPUTS)
             ≥ 2 outputs → (main, 0x0006) replaced by (ep, 0x0006) per output
                     ▼
bind + configure each (endpoint, cluster) ──► ReportingConfigured { ok, failed, outputs, failed_outputs, main_endpoint }
                                                    │
Devices::apply ── outputs non-empty → outputs_configured (state_l<ep> data + order, route = main)  ← first
               └─ reporting_configured (unchanged signature, the other clusters)                   ← then
                                                    │
On/Off report from ep n ── MeasureEvent{endpoint: n} ─► measures_with → state_l<n> / state / ignored
RouteUpdate ─► set_route: endpoint kept for a device with state_l* data (no `definitions` mark)
POST /equipments/:id/orders/state ── order state_l<n> ─► commands_for → endpoint n
GET /devices/:id/equipment-proposal ── propose_all → [L1, L2…] → {…L1, more: [L2…]}
UI: SetupModal creates each; DeviceSelector picker (Sowel's) → computeBindingPlan(candidateByDevice)
```

## Data

| Name | Type | Where | Bound |
| --- | --- | --- | --- |
| `Device.endpoints` (coordinator) | `Vec<u8>`, replaces `endpoint: u8` (main = `endpoints[0]`, `[1]` when none) | RAM, while pairing | 8 (main + 7 in 1..=8) |
| `Setup.todo`, `Setup.ok`, `Setup.failed`, `Device.retry` | `Vec<(u8, u16)>` (endpoint, cluster) instead of `Vec<u16>` | RAM, while pairing | the reporting table's size + `MAX_OUTPUTS` |
| `Setup.others` | `Vec<u8>`: the other endpoints still to ask | RAM, while pairing | 7 |
| `Setup.outputs` | `Vec<u8>`: main and others whose descriptor lists On/Off in | RAM, while pairing | `MAX_OUTPUTS` |
| `Device.multi_output` | `bool`: set when the setup found ≥ 2 outputs, so a retry run reports outputs | RAM, while pairing | 1 |
| `PairingEvent::ReportingConfigured.outputs`, `.failed_outputs` | `Vec<u8>`; both empty for a device with fewer than 2 outputs | event | `MAX_OUTPUTS` |
| `PairingEvent::ReportingConfigured.main_endpoint` | `u8` | event | 1 |
| `radio::MAX_OUTPUTS` | `pub const usize = 4` (= `devices::MAX_ORDERS`, asserted by a test) | constant | listed in `memory_worst_case.rs` |
| Data and order `state_l<n>` | `DeviceData` / `DeviceOrder`, key borrowed from the catalog | `devices.json` (unchanged format: new key strings only) | `MAX_DATA`, `MAX_ORDERS` |
| `catalog::OUTPUT_KEYS` | `[&'static str; 8]` = `state_l1`..`state_l8`, also in `WORDS` | constant | 8 |
| `EquipmentProposal.more` (API, UI) | `EquipmentProposal[]`, absent when empty | JSON answer | `MAX_OUTPUTS - 1` |
| sim `SimDevice.extra_endpoints` | `Vec<ExtraEndpoint { endpoint, input, output, silent, bind_refused, relay_on, configured_attributes }>` | sim; `relay_on` per extra endpoint in the memory file (`#[serde(default)]`) | 7 |

`devices.json` and `device-values.json` do not change format: an output is an ordinary data and
order with a new key; the route (`nwk`, `endpoint`) keeps its shape.

## Design

### Coordinator (`crates/core/src/radio/coordinator.rs`)

- `on_active_endpoints` (~1228): `endpoints = [first] + others in 1..=8, not the first, in order`
  (at most 7 others); none or no answer: `[1]` (the `WaitEndpoints` timeout at ~1898 too). Every
  `device.endpoint` read becomes `device.main_endpoint()`.
- `on_descriptor` (~1263), main endpoint: `todo` as today with `(main, cluster)`. If the inputs list
  On/Off, `main` is in 1..=8 and the device has other endpoints, `Setup.others` takes them and the
  stage goes to new `Stage::SendOtherDescriptor` / `WaitOtherDescriptor { tsn, until }`; otherwise
  the next stage is today's (enrollment, binds, finish), so every other device's frames are
  unchanged.
- `SendOtherDescriptor`/`WaitOtherDescriptor`: one request per endpoint, `ZDO_ANSWER_TIMEOUT_MS`,
  `MAX_ATTEMPTS`. A second timeout, an error answer, or `MAX_BUSY` refusals of the radio drop **that
  endpoint** (`others.remove(0)`, counters reset) and go to the next; the generic branches of
  `drive_setup` (~2101-2117 and ~2190-2193, which call `give_up` and set `no_descriptor`) are not
  taken for these stages: they get their own match arms. An answer listing On/Off in pushes the
  endpoint to `outputs` (more than `MAX_OUTPUTS`: warned, dropped).
- When `others` is empty: if `outputs.len() >= 2`, `(main, 0x0006)` in `todo` is replaced by one
  `(ep, 0x0006)` per output at the same place (the remote tail stays last), and
  `device.multi_output = true`; then today's next stage (`EnrollSendRead` if IAS, `SendBind`, or
  `Finish`).
- `drive_setup` (~2082): the bind and the Configure Reporting use the pair's endpoint.
  `cluster_done` records the pair; `binding_remote`/`remote_tail` unchanged (the remote's pairs
  carry the main endpoint).
- `report_finished`: for a `multi_output` device, the On/Off pairs go to `outputs` /
  `failed_outputs` (their endpoints), not to `ok` / `failed`; for any other device the lists are
  today's. `main_endpoint` is always set. The retry list keeps the failed pairs, and a retry run of
  a multi-output device reports a recovered output in `outputs`.
- `PairingEvent::line`: outputs as `on/off l<n>` at On/Off's place among `ok`, `failed: on/off l<n>`.

### Registry (`crates/core/src/devices/registry.rs`, `catalog.rs`)

- `catalog::output_key(endpoint: u8) -> Option<&'static str>` (1..=8 from `OUTPUT_KEYS`) and
  `catalog::output_endpoint(key: &str) -> Option<u8>` (exactly one of the eight keys).
  `OUTPUT_DATA(key)` / `OUTPUT_ORDER(key)`: `STATE` / `STATE_ORDER` with the key replaced, built as
  `DataSpec` / `OrderSpec` values with a `&'static` key (no change to `add_data` / `add_order`).
- `data_rank` / `order_rank`: an output key ranks as `state`; the sort is stable and outputs are
  added in endpoint order.
- New `Devices::outputs_configured(eui64, outputs, main_endpoint, now, random)`: `ensure`, then for
  each output `add_data(OUTPUT_DATA)` and `add_order(OUTPUT_ORDER)`, sort, and `route.endpoint =
  Some(main_endpoint)` (marks definitions only if it changed). `reporting_configured`'s signature
  (55 call sites in tests) is untouched. `apply` calls `outputs_configured` **before**
  `reporting_configured` when `outputs` is not empty, so the outputs' data come first under
  `MAX_DATA`.
- `measures_with` (~789): for `light_state`: `output_key(event.endpoint)` if the device has that
  data; else skip if the device has any output data; else `state`.
- `set_route` (~753): for a device that has any output data, the endpoint of the update is ignored
  (`nwk` still taken); so alternating reports never set `definitions`.

### Orders (`crates/core/src/orders/resolve.rs`)

- `commands_for` (~200): `endpoint: catalog::output_endpoint(&order.key).unwrap_or(route.endpoint
  .unwrap_or(DEFAULT_ENDPOINT))`. `command_for` is unchanged (boolean, `valueOn`/`valueOff`); the
  radio's read-back already uses the command's target endpoint (`commands.rs` ~315).

### Proposals (`crates/core/src/equipments/propose.rs`, `api/devices.rs`)

- `propose_all(device) -> Vec<Proposal>`: when the device has two or more on/off orders (Sowel's
  `isOnOffOrder`: boolean, category `light_toggle` or `toggle_power`) and `kind_of` gives:
  - `LightOnoff`: one `Proposal` per on/off order, in the device's order: the data of the same key
    and the order, aliased by `rules::resolve_alias` (`state`), with a name suffix `L<n>` (`n` from
    `output_endpoint`);
  - `LightDimmable` / `LightColor`: one `Proposal` from the first candidate, the port of the UI's
    `computeBindingCandidates` for these types (first on/off order and its data, the orders whose
    key contains `brightness` and their data, and for colour the `color_temp` / `color` orders),
    aliased by `resolve_alias`;
  - anything else: `vec![propose(device)?]`.
  A device with fewer than two on/off orders: `vec![propose(device)?]` (today's path, untouched).
  `propose` stays for its callers and tests.
- `api/devices.rs::proposal`: the first item as today's object (name with its suffix when it has
  one), `more` the rest, omitted when empty.

### Interface (`ui/src`)

Built on top of spec 094's changes to `computeBindingPlan` / `planAll` and `binding-candidates.ts`
(094 merges first).

- `api/proposals.ts`: `EquipmentProposal.more?: EquipmentProposal[]`.
- `components/discovery/SetupModal.tsx`: a list of proposals (`[p, ...(p.more ?? [])]`), one name
  input each, created in turn in the room.
- `components/equipments/DeviceSelector.tsx`: Sowel's picker ported unchanged from
  origin/main `DeviceSelector.tsx` ~89-212 and ~323-380 (`candidatesByDevice`, `candidateByDevice`,
  `emitCandidates`, `pickCandidate`, `onCandidateChange`, the radio list under
  `deviceSelector.pickChannel`), for every candidate-based type; without `freeCandidates` and the
  `solar_panel` branch. The keys `deviceSelector.pickChannel` (en "Pick the channel to bind", fr
  "Choisir le canal à lier") come from Sowel's locales.
- `components/equipments/bindingUtils.ts::computeBindingPlan`: option `candidateByDevice`, the
  picked candidate else the first (Sowel's `planDevice`).
- `NewEquipmentForm.tsx`, `EquipmentForm.tsx`, `EquipmentDetailPage.tsx`: keep the picker's choice
  and pass it to the plan. Classes are Sowel's (ported markup); budget: a few hundred bytes gzip of
  170 KB.

### Simulator (`crates/sim`)

- `devices.rs`: `ExtraEndpoint { endpoint, input_clusters, output_clusters, silent: bool,
  bind_refused: Vec<u16>, relay_on, configured_attributes }`; `SimDevice.extra_endpoints`;
  `Kind::RelayDuo` (`relay-duo`) whose `of_kind` preset gives endpoints `[1, 2]`, the relay's
  clusters on 1 and `ExtraEndpoint { endpoint: 2, input: [0x0003, 0x0004, 0x0005, 0x0006], .. }`.
- `ncp.rs`: `Simple_Desc_req` (~1059): with no extra endpoints, today's answer whatever the endpoint;
  with some, endpoint 1 → main clusters, an extra endpoint → its clusters (nothing when `silent`),
  any other → status `0x82`. Bind (~1087) and Configure Reporting read the destination endpoint (the
  Bind_req's source endpoint byte) and use that endpoint's `bind_refused` / attributes. On/Off
  commands and reads addressed to an extra endpoint use its `relay_on` and answer from that
  endpoint (`incoming(..., endpoint, ...)`).
- `scenario.rs`: `endpoint` on a report (`Option<u8>`, 1 or 2, only for `relay-duo`); the report
  frame is sent from that endpoint. `memory.rs`: the extra endpoints' `relay_on`, `#[serde(default)]`.
- `scenarios/relay-duo.json`.

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/radio/coordinator.rs` | endpoints kept, other descriptors (own stages), (endpoint, cluster) pairs, outputs and main endpoint in `ReportingConfigured`, `MAX_OUTPUTS`, line |
| `crates/core/src/radio/mod.rs` | re-export `MAX_OUTPUTS` |
| `crates/core/src/devices/catalog.rs` | `OUTPUT_KEYS`, `output_key`, `output_endpoint`, ranks, `WORDS` |
| `crates/core/src/devices/registry.rs` | `outputs_configured`, `apply` order, `measures_with` key choice, `set_route` keeps a multi-output endpoint |
| `crates/core/src/devices/model.rs` | comment of `Route` |
| `crates/core/src/orders/resolve.rs` | endpoint from the key |
| `crates/core/src/equipments/propose.rs` | `propose_all`, on/off and light candidates |
| `crates/core/src/api/devices.rs` | `more` |
| `crates/core/tests/coordinator.rs`, `radio.rs`, `devices.rs`, `orders.rs`, `propose.rs`, `proposals.rs`, `api.rs`, `sowel_json.rs`, `memory_worst_case.rs` | tests of the plan |
| `crates/sim/src/{devices,ncp,scenario,memory}.rs`, `crates/sim/src/ncp/tests.rs`, `crates/sim/tests/devices.rs`, `crates/sim/tests/scenario.rs`, `crates/sim/tests/memory.rs` | extra endpoints, `relay-duo` |
| `crates/host/tests/sim.rs` (or the e2e it uses) | the scenario end to end, garage unchanged |
| `scenarios/relay-duo.json` | new |
| `ui/src/api/proposals.ts`, `ui/src/components/discovery/SetupModal.tsx` (+ test) | several proposals |
| `ui/src/components/equipments/DeviceSelector.tsx`, `bindingUtils.ts`, `NewEquipmentForm.tsx`, `EquipmentForm.tsx`, `EquipmentDetailPage.tsx` (+ tests) | Sowel's picker, `candidateByDevice` |
| `ui/src/i18n/*` | `deviceSelector.pickChannel` if missing |
| `docs/living-spec/README.md`, `docs/sowel-subset.md`, `docs/design-system.md`, `docs/architecture.md`, `docs/decisions.md` (D119), `docs/specs-index.md` | delta, decision, index |

## What is reused

- The setup's stage machine and its retry rules (`Stage`, `MAX_ATTEMPTS`, `MAX_BUSY`): the other
  descriptors are two more stages of the same shape as `SendDescriptor`, with their own failure arm.
- The zone-flag data added on the fly (`data_for_zone_flag`, spec 009) for a data built at run time.
- Sowel's `computeBindingCandidates` already ported in `ui/src/lib/binding-candidates.ts` (spec
  019): only the picker and `candidateByDevice` are new; the core's `propose_all` ports the same
  rules for the three light types.
- The simulator's `relay` kind for the relay behaviour, extended to extra endpoints.
