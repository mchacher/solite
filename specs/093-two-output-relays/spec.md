# Spec 093: Two-output relays

## Context

Roadmap row "Two-output relays" (in progress, the user's choice, 2026-12-01). The author's
production Sowel home has a relay with two outputs, a Sonoff MINI DUO (Zigbee, model id
`MINI-ZB2GS`): one On/Off cluster on endpoint 1, another on endpoint 2. Zigbee2MQTT exposes it as
`state_l1` and `state_l2`, and Sowel's Zigbee2MQTT plugin turns those into two data and two orders
of the same device. Sowel's spec 153 (ventilation, `vmc`) is built on exactly that device.

Today Solite keeps **one endpoint per device**: the identification keeps the first endpoint the
device lists (`crates/core/src/radio/coordinator.rs`, `on_active_endpoints`, "The first endpoint the
device lists"), the reporting setup asks the descriptor of that endpoint only, and every order goes
to the device's single route endpoint, which follows the last On/Off frame
(`radio/commands.rs::note_route_of`, `devices/registry.rs::set_route`). A MINI DUO paired today
shows and switches its first output only, a report from its second output overwrites the first's
`state`, and after such a report the orders go to the second output.

The parallel spec 094 adds the `vmc` type (two relay orders `low` and `high`); Sowel's `vmc`
candidate takes the device's two on/off orders sorted by key (`state_l1` becomes `low`, `state_l2`
`high`). This spec names the keys so that it can. Spec 094 merges first; this spec builds on its
binding-plan changes.

Sowel's sources (origin/main of `../sowel`; `src/shared/types.ts` wins over the docs):

- `src/shared/types.ts`: `DeviceData` (`key`, `type`, `category`), `DeviceOrder` (`key`, `type`,
  `category`, `valueOn`, `valueOff`), `DataCategory` `light_state`, `OrderCategory`
  `light_toggle`;
- the Zigbee2MQTT plugin (`mchacher/sowel-plugin-zigbee2mqtt`, Sowel's `plugins/registry.json`),
  `src/z2m-parser.ts`: the key is the expose's `property` verbatim (`state_l1`), the expose's
  `endpoint` field is not read; `RELAY_STATE_PROPERTY = /^state(_.+)?$/` makes a binary
  `state_<x>` a data of category `light_state` and an order of category `light_toggle`, with
  `valueOn`/`valueOff` `ON`/`OFF` (test "treats endpoint-suffixed binary `state_lN` channels as
  relays");
- `src/shared/binding-candidates.ts`: `isOnOffOrder` (a boolean order of category `light_toggle`
  or `toggle_power`), one candidate per on/off order for `light_onoff`, `switch`, `pool_pump`,
  `light_dimmable`, `light_color` and `gate`, one grouped candidate for `vmc`;
- `ui/src/components/equipments/bindingUtils.ts`, `computeBindingPlan`/`planDevice`: a
  candidate-based type binds only the chosen candidate's keys (`candidateByDevice`, default the
  first), under `resolveAlias` (`light_state` and `light_toggle` give `state`);
- `ui/src/components/equipments/DeviceSelector.tsx` (~323-380): the candidate picker, a list of
  radio buttons under the title `deviceSelector.pickChannel` ("Pick the channel to bind" /
  "Choisir le canal à lier"), each the candidate's label and its keys, shown under a selected
  device that has more than one candidate;
- `specs/153-vmc-equipment/`: "a 2-channel Zigbee relay (e.g. Sonoff MINI DUO, endpoints
  `state_l1`/`state_l2`)".

## Goals

1. A relay whose first endpoint has On/Off and that has On/Off on two or more of its endpoints 1
   to 8 gets one state data and one order per such endpoint, named as Sowel's Zigbee2MQTT plugin
   names them (`state_l1`, `state_l2`...), each reporting and switching its own output.
2. Every other device (a ZBMINIR2, a plug, a bulb, a sensor, a remote, an alarm device) is
   identified, set up, named and switched exactly as today, with the same radio traffic; stored
   devices keep their keys, nothing is migrated.
3. Pairing a two-output relay and picking its room proposes one `light_onoff` per output; the
   equipment form can bind any channel of a device that offers several (Sowel's picker).
4. A simulated MINI DUO and a scenario show it on the Mac without the dongle.

## Out of scope

Each goes to the roadmap inbox (see "Roadmap inbox"):

- Per-output metering (a two-channel plug with one meter per output), as Sowel's candidates leave
  it out: Electrical Measurement and Metering stay those of the first endpoint.
- Level Control and Color Control on more than one endpoint (a two-gang dimmer): only On/Off gets
  per-endpoint keys; brightness and colour stay those of the first endpoint.
- Model-specific channel names (Aqara's `left`/`right`, Tuya relays whose `l1`..`l4` are other
  endpoints): Solite reads generic clusters and has no per-model converter; the key is built from
  the endpoint number (R2).
- Sowel's `freeCandidates` filter (hiding a channel already bound) in the picker.
- A relay whose first endpoint has no On/Off (its outputs on other endpoints only): unsupported, as
  today.
- Outputs on endpoints above 8.
- A remote with output clusters on several endpoints (a two-gang wall switch): its output clusters
  stay those of the first endpoint (spec 049), unchanged.
- Ventilation (`vmc`): spec 094.
- Converting a MINI DUO paired before this version: it is deleted and paired again (R2.4).

## Requirements

### R1: The other endpoints of a relay are asked for their clusters

R1.1. The identification keeps the endpoints of the `Active_EP_rsp` in the order listed: the first
is the device's **main endpoint**, as today (the Basic read, the identification and every cluster
set up today use it); the others are kept only when they are 1 to 8 (the possible keys of an output,
R2), at most 7. No answer, or an answer that lists none: endpoint 1, as today.

R1.2. The reporting setup asks the `Simple_Desc_req` of the main endpoint first, as today (its
failure is `no descriptor`, as today). **Only when that descriptor lists On/Off (`0x0006`) among its
input (server) clusters and the main endpoint is 1 to 8** are the other endpoints kept asked, one
at a time, with the same timeout and the same one retry. For every other device (a sensor, a
remote, an alarm device, a bulb or relay whose other endpoints are none) no other request is sent:
its radio traffic is today's, frame for frame.

R1.3. Another endpoint that does not answer twice, answers with an error status, finds the radio
busy `MAX_BUSY` times, or lists no On/Off input cluster, adds nothing; the setup goes on with the
next endpoint, then the enrollment and the binds (it never gives the setup up and never sets `no
descriptor`). A debug log line: `pairing: <address> endpoint <n> gave no descriptor`.

R1.4. The device's **outputs** are the main endpoint and the other endpoints whose descriptor lists
On/Off among its input clusters, in endpoint order, at most `MAX_OUTPUTS` (4, the registry's
`MAX_ORDERS`: each output is one order). A fifth On/Off endpoint or more is not an output:
`pairing: <address> has more than 4 outputs, endpoint <n> ignored` (warning, once per endpoint).

R1.5. **A device with one output or none is set up exactly as today**: the clusters of the main
endpoint, `state` for its On/Off.

R1.6. **A device with two outputs or more** (a multi-output device): the main endpoint's clusters
other than On/Off are set up as today; the On/Off cluster is bound and configured (the reporting of
OnOff in today's table) **on each output's endpoint**, one after the other. Each output's bind or
configure that fails is retried once when the device next speaks, as a cluster is today. A remote's
output clusters (spec 049) are those of the main endpoint, unchanged.

R1.7. The `reporting:` line names each output's On/Off with its suffix:
`reporting: 0x<address> on/off l1, on/off l2, power` and `failed: on/off l2` for an output that
failed; a device with one output keeps today's `on/off`.

### R2: Each output has its data and its order, as Sowel's

R2.1. An output on endpoint `n` (1 to 8) gets the data `state_l<n>` (type `boolean`, category
`light_state`) and the order `state_l<n>` (type `boolean`, category `light_toggle`, `valueOn`
`ON`, `valueOff` `OFF`): the names, types and categories Sowel's Zigbee2MQTT plugin gives a MINI
DUO's `state_l1` and `state_l2`. A multi-output device has no plain `state` data or order (as
Zigbee2MQTT's MINI DUO exposes none).

R2.2. The key comes from the endpoint number, not from a rank: outputs on endpoints 1 and 3 are
`state_l1` and `state_l3`. For the MINI DUO (endpoints 1 and 2) and the usual multi-gang relays
(endpoints 1 to N) this is Zigbee2MQTT's `l1`..`lN`. The eight keys `state_l1` to `state_l8` are
constant text of the catalog.

R2.3. The outputs' data and orders are added **before** the data of the device's other clusters,
so they are kept first under `MAX_DATA` (8); then they are listed where `state` is in the table of
spec 008 (after the zone data, before `brightness`), in endpoint order; the orders first, in
endpoint order.

R2.4. Nothing is converted. A MINI DUO paired before this version keeps `state` and its first
output only. To get both outputs it is **deleted, then paired again** (Devices, delete; then
pairing): it comes back as a new device with `state_l1` and `state_l2`, its equipments to be bound
again. Paired again without being deleted, it keeps its stored `state` data and order beside the new
`state_l1` and `state_l2`: that `state` gets no more values and its order goes to the main endpoint;
the living spec says to delete it first.

R2.5. Bounds: at most 4 outputs (R1.4), so at most 4 `state_l<n>` orders (`MAX_ORDERS`) and 4 data;
with R2.3 the outputs' data come before any other under `MAX_DATA`.

### R3: Measures go to their output

R3.1. An On/Off report (or the state read back after an order) coming from endpoint `n` of a device
that has a data `state_l<n>` sets that data. A device with no `state_l*` data sets its `state`, as
today. A report from an endpoint that is no output of a device that has `state_l*` data is ignored.

R3.2. Every value is a `device.data.updated` event with its key, as today; the equipment bound to
it gets its `equipment.data.changed` under its alias.

### R4: Orders go to their output's endpoint; the route stays on the main endpoint

R4.1. An order whose key is `state_l<n>` (`n` 1 to 8) is sent to endpoint `n` of the device; any
other order goes to the device's route endpoint, as today (`DEFAULT_ENDPOINT` 1 when none is
known). The state is read back from the same endpoint (R3).

R4.2. When its outputs are set up, a multi-output device's route endpoint is set to its main
endpoint, and from then on its On/Off, Level, Color, Window Covering or Thermostat frames no longer
change it (`set_route` keeps the endpoint of a device that has `state_l*` data; the network address
still follows the frames). So the reports of its outputs, alternating between endpoints, never
mark the definitions changed and never trigger a write of `devices.json`. Any other device's route
follows its frames, as today.

R4.3. The values accepted, the answers and the errors are those of `state` today (`true`/`false`,
`"on"`/`"off"`, `"toggle"`...; 502 with the reason; `Invalid value for <alias>`).

R4.4. A zone order and a recipe's order reach each output through the equipment bound to it, as
today.

R4.5. **After a rollback to an older release** (D54: a release reads what its successor wrote):
the older release keeps the `state_l<n>` data and orders as stored (unknown keys are kept), sets
none of them from the reports (it looks for `state`), and sends their orders to the device's route
endpoint, the main one stored by this release, until a frame moves it. Nothing is lost; the outputs
work again once this release is back.

### R5: Proposals and the equipment form

R5.1. `GET /api/v1/devices/:id/equipment-proposal` for a multi-output device follows Sowel's
candidates:

- when the type is `light_onoff`, it proposes **one `light_onoff` per output**: each binds that
  output's data and order under the alias `state`, and nothing else; the answer is today's object
  for the first output, named `<device name> L<n>`, plus a field `more`: the same object for each
  other output, in endpoint order;
- when the type is `light_dimmable` or `light_color` (a brightness or a colour on the main
  endpoint), it proposes one equipment bound as the interface's form binds the device's **first
  candidate** (`bindingUtils.ts` ~436: the first on/off order `state_l<first>` with its data, the
  brightness orders and data, and for a colour light the colour temperature and colour orders),
  under Sowel's aliases, named as today, without `more`.

A device with one output or none answers as today, without `more`.

R5.2. In Discovery, the "Set up" dialog shows one name field per proposed equipment (each
prefilled with its proposal's name) and creates each in the chosen room, bindings included; the
recipe proposals that follow see all of them. A failure while creating one stops there and shows
the text, as today; the equipments already made stay.

R5.3. In the equipment form (Equipments, "Add equipment", and an equipment's device editing), a
selected device that has more than one candidate for the type, for **every candidate-based type**
(`light_onoff`, `light_dimmable`, `light_color`, `switch`, `pool_pump`, `gate`, and `vmc` once
spec 094 is in), shows Sowel's picker, ported unchanged: under the title "Pick the channel to bind"
(`deviceSelector.pickChannel`), one radio button per candidate, its label and its keys in
parentheses, the first picked when the device is selected; the binding plan binds only the picked
candidate's keys (Sowel's `candidateByDevice`). A device with one candidate shows no picker, as
today. Sowel's solar-panel branch (`ch<N>` labels and live power) is not ported (no solar panel on
the box).

### R6: The simulated two-output relay

R6.1. A simulated device gets a list of **extra endpoints**, each with its number, its input and
output clusters, and its own test settings: never answering its descriptor (`silent`), and the
clusters whose bind it refuses (`bind_refused`). A device with no extra endpoint answers every
`Simple_Desc_req` with its main clusters, as today; a device with extra endpoints answers an
endpoint it does not have with status `0x82` (invalid endpoint).

R6.2. The kind `relay-duo` is a preset: identity `SONOFF` / `MINI-ZB2GS`, mains, endpoints 1 and 2,
endpoint 1 with the clusters of the `relay` kind (Basic, Identify, Groups, Scenes, On/Off), extra
endpoint 2 with Identify, Groups, Scenes and On/Off. Each endpoint answers its own bind and
Configure Reporting; an On, Off or Toggle sent to an endpoint switches that output only, and its
Default Response, read answer and report come from that endpoint.

R6.3. A scenario report of a `relay-duo` takes `light_state` and an optional `endpoint` (1 or 2, 1
by default); any other value of `endpoint`, or `endpoint` on another kind, is an error naming the
event and the field.

R6.4. `scenarios/relay-duo.json`: one MINI DUO that joins, then reports output 1 on and output 2
off. The simulated radio's memory file keeps the second output's state (a file without it reads as
off).

### R7: Memory and size

The coordinator keeps up to 8 endpoint numbers per device being paired (at most 32 devices: 256
bytes), and the setup's list of what to do becomes pairs (endpoint, cluster) instead of clusters;
the registry's bounds (`MAX_DATA` 8, `MAX_ORDERS` 4) are unchanged and cover the outputs. The
output keys are constant text (no allocation). `memory_worst_case.rs` lists the new public bound
`MAX_OUTPUTS`. The interface grows by the picker (ported, about 1 KB of source) and the dialog's
list of names: a few hundred bytes gzip against the 170 KB gzip budget, checked by `npm run
check:bundle`.

## Living spec delta

### docs/living-spec/README.md

**"Pairs a device"**, after the bullet "after identification, the host sets up the device's
reporting: ..." add:

- New: "- a relay whose first endpoint has the on/off cluster also has its other endpoints 1 to 8
  asked for their clusters; when two or more of them carry on/off (a two-output relay such as the Sonoff
  MINI DUO) each is an **output**, at most 4 (a fifth is ignored, `pairing: <address> has more than
  4 outputs, endpoint <n> ignored`): the host binds and configures the on/off cluster on each
  output's endpoint (`reporting: <address> on/off l1, on/off l2`, `failed: on/off l2` for one that
  failed, tried once more when the device next speaks); its other clusters are those of its first
  endpoint, as for any device; an endpoint that does not answer, or answers an error, adds nothing.
  Any other device's other endpoints are not asked;"

**"Keeps devices, in Sowel's format"**, after the paragraph of the data names, add:

- New: "A relay with two outputs or more (see "Pairs a device") has, for the output on endpoint
  `n`, the data `state_l<n>` (light_state) and the order `state_l<n>` (light_toggle, `ON` / `OFF`)
  instead of `state`, as Sowel's Zigbee2MQTT plugin names a Sonoff MINI DUO's two outputs
  (`state_l1`, `state_l2`); they come before its other data under the bound of 8; each output's
  reports set its own data and each order goes to its own endpoint, and the device's kept endpoint
  stays its first one whatever output reports. A two-output relay paired before this version keeps
  `state` (its first output only): delete it, then pair it again, to get both outputs (paired again
  without deleting it, it keeps a `state` that no longer changes). An older release run after a
  rollback keeps these data and orders but sets none of them and sends their orders to the first
  endpoint."

**"Serves Sowel's API from the box", Proposals**, after "bindings under Sowel's aliases, `state_2`
for a second `state`, at most 8 of each kind." add:

- New: "A relay with two outputs or more is proposed as one `light_onoff` per output, each bound to
  its output's `state_l<n>` data and order under `state` and named `<device name> L<n>`: the answer
  is the first one, with a field `more` listing the others (absent for any other device); one with
  a brightness or a colour is proposed once, bound to its first output with its brightness (and
  colour), as the form's first candidate."

and replace in the Discovery sentence "the proposed equipment (name editable)" with "the proposed
equipment, or one per output of a multi-output relay (each name editable)".

**"Serves Sowel's API from the box", Orders**: after "Each device's last network address and
endpoint are kept, so a relay is reachable after a restart before it speaks." add "An order bound
to an output's `state_l<n>` goes to endpoint `n`."

**"Shows the home in the browser", Equipments**: after "Only what the type uses is bound, under
Sowel's names (...)," add "a selected device that offers the type several channels (a two-output
relay for a light, a switch, a pool pump or a gate) shows Sowel's list "Pick the channel to bind",
one radio button per channel with its keys, the first picked, and only the picked one is bound;".

**"Runs without the dongle"**: add the table row
`| relay-duo | SONOFF MINI-ZB2GS (Sonoff MINI DUO, two outputs on endpoints 1 and 2) | light_state on / off of the output an On, Off or Toggle was sent to, from its endpoint; a report takes light_state and endpoint (1 or 2, 1 by default) |`
and add `scenarios/relay-duo.json` (one two-output relay) to the list of shipped scenarios.

### docs/sowel-subset.md

- New, in "Deviations", a paragraph beside the other "Differences of value" paragraphs:
  "Differences of value in the multi-output relays (D119), no new name: a relay's outputs are
  `state_l<n>` from the endpoint number (1 to 8), as Sowel's Zigbee2MQTT plugin names a MINI DUO's;
  model-specific names (`left`, `right`, Tuya's remapped channels) are not produced; at most 4
  outputs; the equipment form's picker does not hide a channel already bound (Sowel's
  `freeCandidates`), and its solar-panel labels are not ported."
- Changed: the `D90` line of the equipment-proposal route says the answer may carry `more`.

### docs/design-system.md

- Line 57 (`EquipmentsPage`, `EquipmentForm`, `DeviceSelector` row): "Sowel's candidates for
  lights, switches and shutters" → "Sowel's candidates for lights, switches and shutters, and its
  channel picker (`deviceSelector.pickChannel`, ported unchanged without the solar-panel labels,
  spec 093)".
- Line 63 (`binding-candidates.ts` row): "the candidates of the lights (...), switches and shutters
  (...)" → add "; `computeBindingPlan` takes the picked candidate per device (`candidateByDevice`,
  spec 093)".

### docs/architecture.md

- Changed: after the sentence of `devices.json` ("...and each device's last network address and
  endpoint"), add "(a multi-output relay keeps its first endpoint; its outputs' orders are
  addressed by their key, `state_l<n>`)".

### No longer true

Searched in `docs/`, `README.md`, `CLAUDE.md`, `.claude/skills/` and the code comments below, for
"first endpoint", "one endpoint", "its endpoint", "single endpoint", "the endpoint", "channel",
"candidate", "picker", "Solite's devices have one":

- `ui/src/components/equipments/bindingUtils.ts:438`: "several: the first one (Solite's devices have
  one)" → "several: the one picked in the form (Sowel's `candidateByDevice`), else the first".
- `ui/src/components/equipments/DeviceSelector.tsx:2`: "Cut (spec 018): the candidate channel
  picker, ..." → the picker removed from the cuts; "Spec 093: the channel picker is ported, without
  `freeCandidates` and the solar-panel labels."
- `crates/core/src/radio/coordinator.rs:1238`: "The first endpoint the device lists, or endpoint 1
  if it gives none." → "The first endpoint the device lists is its main endpoint (endpoint 1 if it
  gives none); its other endpoints 1 to 8 are kept for a relay's outputs."
- `crates/core/src/devices/model.rs:487`: "the endpoint its On/Off, Level Control and Color Control
  frames come from" → add "(a multi-output relay keeps its main endpoint, spec 093)".
- `crates/core/src/radio/commands.rs:93`: `RouteUpdate.endpoint` comment stays true (the radio still
  tells it); the registry's `set_route` comment gets "a multi-output relay's endpoint is kept".
- `docs/design-system.md:57`, `:63`: above.
- `docs/living-spec/README.md` "Pairs a device": "it binds each standard cluster the device has" stays
  true for the main endpoint; the new bullet says what happens on the others. None else found in
  `docs/` for the names searched.

## Acceptance criteria

- [ ] With `scenarios/relay-duo.json`, the paired device lists the data `state_l1` and `state_l2` and
      the orders `state_l1` and `state_l2` (`GET /api/v1/devices/:id`), with category
      `light_state` / `light_toggle`, and no `state`.
- [ ] The scenario's reports set `state_l1` to `true` and `state_l2` to `false`, and do not rewrite
      `devices.json`.
- [ ] `GET /api/v1/devices/:id/equipment-proposal` gives a `light_onoff` "<name> L1" bound to
      `state_l1` and `more` with one "<name> L2" bound to `state_l2`.
- [ ] Discovery's "Set up" makes both equipments in the chosen room; switching each from the
      dashboard or `POST /equipments/:id/orders/state` switches that output only (the other's data
      unchanged).
- [ ] In "Add equipment" (light on/off), selecting the MINI DUO shows "Pick the channel to bind"
      with `state_l1` and `state_l2`; picking `state_l2` binds `state_l2` only.
- [ ] The `relay` and `garage` scenarios give the same devices, keys, lines and radio frames as
      before.
- [ ] The device serialises as Sowel's `DeviceWithDetails` with `state_l1` and `state_l2` as a MINI
      DUO paired through Zigbee2MQTT (a `sowel_json.rs` test), which is what an attached Sowel reads.

## Edge cases

- A device with 3 outputs (endpoints 1, 2, 3): `state_l1`, `state_l2`, `state_l3`; with 5 or more,
  the first 4 only, one warning per ignored endpoint.
- An endpoint without On/Off (Identify only): no output. An endpoint above 8 (242 Green Power, 11):
  never asked.
- Outputs on endpoints 1 and 3: `state_l1` and `state_l3`.
- A sensor or a remote listing endpoints 1 and 2: one `Simple_Desc_req`, as today.
- A relay listing endpoints 1 and 242: one `Simple_Desc_req` (242 is not kept).
- An endpoint that answers nothing, an error, or finds the radio busy: left out, the setup goes on;
  a relay whose only other On/Off endpoint is left out is a single-output device (`state`).
- The main endpoint gives no descriptor: `no descriptor` as today, the other endpoints not asked.
- An output whose bind fails: `failed: on/off l2`, retried when the device next speaks; its data and
  order are added when the retry succeeds.
- A relay whose main endpoint has no On/Off but endpoint 2 has: unsupported as today (nothing asked).
- A remote (output clusters On/Off on endpoint 1, no On/Off input cluster): unchanged, `action`
  only, its other endpoints not asked.
- `MAX_DATA`: the outputs' data come first, so a 4-output relay with metering keeps its 4 states and
  the first 4 other data.
- A multi-output device with brightness: proposed once, bound as the first candidate.
- A report from an endpoint that is not an output of a multi-output device: ignored.
- Reports alternating between endpoints 1 and 2: the route stays on endpoint 1, `devices.json` is
  not rewritten.
- An old stored MINI DUO (`state`): unchanged, first output only; paired again without being
  deleted, a `state` that no longer changes beside the outputs (the living spec says to delete it).
- A rollback to an older release: the outputs kept, not updated, their orders to the first endpoint.
- A scenario `endpoint` of 3, 0 or a string, or `endpoint` on a `relay`: refused, naming the event
  and the field.

## Sowel contract

- Mirrors: `DeviceData` and `DeviceOrder` of `src/shared/types.ts` (keys `state_l<n>`, type
  `boolean`, categories `light_state` and `light_toggle`, `valueOn`/`valueOff` `ON`/`OFF`), as
  Sowel's Zigbee2MQTT plugin (`src/z2m-parser.ts`, `RELAY_STATE_PROPERTY`) produces them for a MINI
  DUO; Sowel's `computeBindingCandidates` (`src/shared/binding-candidates.ts`); the picker of
  `ui/src/components/equipments/DeviceSelector.tsx` and `candidateByDevice` of `bindingUtils.ts`.
- Differences of value (D119): the key comes from the endpoint number (1 to 8), not from a
  per-model name map; at most 4 outputs; Sowel has no automatic proposal
  (`GET /devices/:id/equipment-proposal` and its `more` field are Solite's own, D90); the picker
  does not hide channels already bound and has no solar-panel labels.

## How the user will check it

On the Mac, no dongle:
`cargo run -p solite-host -- --sim scenarios/relay-duo.json --serve --speed 10`, then the interface
on `:8080`: Discovery shows the MINI DUO; "Set up" proposes two lights on/off ("MINI-ZB2GS xxxx L1",
"... L2"); after choosing a room, the dashboard shows both, and each switches its own output (the
device page shows `state_l1` and `state_l2` change separately). In "Add equipment", the picker
lists both outputs. `curl` on `/api/v1/devices/:id` shows the keys. The real MINI DUO of the
author's home is checked at a later box session (not part of this spec's demo: no flash).

## Roadmap inbox

Lines for the inbox of `docs/roadmap.html` (added on `main` by the session, D101):

- Per-output metering of a multi-channel plug (spec 093 keeps the first endpoint's meter).
- Two-gang dimmers: Level and Color per endpoint (spec 093 does On/Off only).
- Named channels of Aqara (`left`/`right`) and Tuya relays whose channels are other endpoints.
- Sowel's `freeCandidates` in the equipment form's picker (hide a channel already bound).
- A relay whose first endpoint has no On/Off (outputs on other endpoints only).

## Decided in autonomy

The user granted autonomy (2026-12-01): no questions, these were decided and are open to review.

1. **Key from the endpoint number** (`state_l<endpoint>`, endpoints 1 to 8, constant keys), not
   from the rank of the output: no mapping to store, an order's endpoint is read from its key, and
   it is Zigbee2MQTT's name for the MINI DUO and the usual multi-gang relays.
2. **Two outputs or more switch to `state_l<n>`**, one output keeps `state`: Zigbee2MQTT's own
   rule (a single relay exposes `state`, the DUO no `state`).
3. **Other endpoints are asked only when the main endpoint lists On/Off** (spec review, Q2):
   sensors, remotes and alarm devices keep today's traffic exactly; a relay whose first endpoint
   has no On/Off stays unsupported (roadmap inbox).
4. **At most 4 outputs**, the registry's `MAX_ORDERS`, unchanged; their data added first under
   `MAX_DATA`.
5. **Only On/Off goes per endpoint**; metering, level, colour and remotes stay on the main endpoint.
6. **No conversion of an old DUO** (spec review, Q1): it is deleted and paired again; the living
   spec says so.
7. **A multi-output relay's route stays on its main endpoint**: the outputs' reports neither move it
   nor rewrite `devices.json`.
8. **The proposal gives one `light_onoff` per output** (first as today's object, others in `more`,
   named `<device name> L<n>`); a dimmable or colour one follows the first candidate, as the form.
9. **Sowel's picker is ported unchanged** (radio list, every candidate-based type), without
   `freeCandidates` and the solar-panel labels.
10. **The simulator gets extra endpoints** with per-endpoint settings; `relay-duo` (`SONOFF` /
    `MINI-ZB2GS`) is a preset.
11. **The demo is on the Mac only**: no flash for this spec.
