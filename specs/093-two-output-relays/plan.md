# Plan: Spec 093

**Coordination**: spec 094 (`vmc`) is built now and merges first. This branch is rebased on it before
step 9 and adapts its own `computeBindingPlan` / `planAll` and `binding-candidates.ts` changes on top
of 094's (the `vmc` candidate and its `low`/`high` aliases stay as 094 made them; the picker then
also serves `vmc` when a device has more than one candidate).

## Steps

- [ ] 1. Living spec updated (`docs/living-spec/README.md`, `docs/sowel-subset.md`,
      `docs/design-system.md`, `docs/architecture.md`, the comments of "No longer true"), D119 in
      `docs/decisions.md`; the roadmap inbox lines of spec.md added on `main` by the session
- [ ] 2. Types of the core: `MAX_OUTPUTS`, `ReportingConfigured.outputs` / `failed_outputs` /
      `main_endpoint`, `catalog::OUTPUT_KEYS`, `output_key`, `output_endpoint`
- [ ] 3. Coordinator: endpoints kept, other descriptors with their own failure arm, (endpoint,
      cluster) pairs, outputs, line
- [ ] 4. Registry: `outputs_configured` before `reporting_configured`, measures by endpoint,
      `set_route` keeps a multi-output endpoint
- [ ] 5. Orders: endpoint from the key
- [ ] 6. Proposals: `propose_all`, the API's `more`
- [ ] 7. Simulator: extra endpoints, `relay-duo` preset, scenario `endpoint`, memory,
      `scenarios/relay-duo.json`
- [ ] 8. Adapters: host and firmware take the event's new fields through the registry (no code of their
      own expected; checked by the build)
- [ ] 9. Interface (after rebasing on 094): `more` in the Set up dialog, Sowel's picker and
      `candidateByDevice`
- [ ] 10. Demo on the Mac with `scenarios/relay-duo.json`, screenshots of the dialog, the picker
      and the dashboard

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core `radio::coordinator` (tests/coordinator.rs) | 1. Nominal: a relay listing endpoints 1 and 2, both with On/Off in | the descriptors of 1 then 2 asked; On/Off bound and configured on 1 then 2; `ReportingConfigured { outputs: [1, 2], failed_outputs: [], main_endpoint: 1 }`, 0x0006 not in `ok` |
| core `radio::coordinator` | 2. Unchanged: a ZBMINIR2 (endpoint 1 only) | one descriptor request; frames, event and line identical to today's (`ok` has 0x0006, `outputs` empty) |
| core `radio::coordinator` | 3. A sensor listing endpoints 1 and 2 (no On/Off on 1) | exactly one `Simple_Desc_req`; frames and event as today |
| core `radio::coordinator` | 4. A relay listing endpoints 1 and 242 | exactly one `Simple_Desc_req` (242 not kept); single output |
| core `radio::coordinator` | 5. Three outputs (endpoints 1, 2, 3) | `outputs: [1, 2, 3]` |
| core `radio::coordinator` | 6. Five On/Off endpoints (1 to 5) | `outputs` the first 4; one warning naming endpoint 5 |
| core `radio::coordinator` | 7. Endpoints 1, 2, 11 listed | 11 never asked |
| core `radio::coordinator` | 8. An endpoint without On/Off (1 On/Off, 2 Identify only) | single output: `ok` has 0x0006 on endpoint 1, `outputs` empty |
| core `radio::coordinator` | 9. Outputs on endpoints 1 and 3 (2 without On/Off) | `outputs: [1, 3]` |
| core `radio::coordinator` | 10. The second endpoint never answers its descriptor | asked twice, then dropped; the setup binds endpoint 1 and finishes; single output; `no_descriptor` false |
| core `radio::coordinator` | 11. The second endpoint answers with an error status | dropped at once, the setup goes on |
| core `radio::coordinator` | 12. The radio is busy `MAX_BUSY` times for the second endpoint's descriptor | that endpoint dropped, the setup goes on (no `give_up`, `no_descriptor` false, the main's clusters set up) |
| core `radio::coordinator` | 13. The main endpoint gives no descriptor | `no_descriptor: true`, the other endpoints not asked (as today) |
| core `radio::coordinator` | 14. The bind of output 2 is refused | `outputs: [1]`, `failed_outputs: [2]`; at the device's next message a retry binds endpoint 2 and reports `outputs: [2]` |
| core `radio::coordinator` | 15. Only endpoint 2 has On/Off (main without) | one `Simple_Desc_req`, nothing set up for On/Off, as today |
| core `radio::coordinator` | 16. A remote (endpoint 1 outputs On/Off and Level, endpoint 2 outputs On/Off) | one `Simple_Desc_req`, bound on endpoint 1's outputs only, `action` in `ok`, `outputs` empty |
| core `radio::coordinator` | 17. A multi-output plug (endpoints 1 and 2 On/Off, metering on 1) | metering clusters on endpoint 1 in `ok`, `outputs: [1, 2]` |
| core `radio::coordinator` | 18. The `reporting:` line | `on/off l1, on/off l2` at On/Off's place; `failed: on/off l2`; a single-output device prints `on/off` as today |
| core `radio::coordinator` | 19. Active_EP answer lists nothing, or no answer | endpoint 1 used, no other endpoint (as today) |
| core `devices::catalog` (unit) | 20. `output_key` and `output_endpoint` | `output_key(1) == Some("state_l1")`, `output_key(8) == Some("state_l8")`, `None` for 0 and 9; `output_endpoint("state_l2") == Some(2)`; `None` for `state`, `state_l0`, `state_l9`, `state_l01`, `state_lx`, `state_left` |
| core `devices::catalog` (unit) | 21. Every constant text listed | the existing test sees `state_l1`..`state_l8` in `WORDS` |
| core `devices::registry` (tests/devices.rs) | 22. Nominal: an event with `outputs [1, 2]`, main 1 | data `state_l1`, `state_l2` (boolean, `light_state`), orders `state_l1`, `state_l2` (boolean, `light_toggle`, `ON`/`OFF`), no `state`, in endpoint order where `state` ranks; route endpoint 1 |
| core `devices::registry` | 23. Unchanged: `ok [0x0006]`, no outputs | `state` data and order as today; `outputs_configured` not called |
| core `devices::registry` | 24. Outputs first under `MAX_DATA`: `outputs [1, 2, 3, 4]` and clusters giving 6 more data | the 4 states kept, then the first 4 other data; the others logged once each |
| core `devices::registry` | 25. A stored device with `state_l1`/`state_l2` loaded from `devices.json` | keys kept, borrowed from the catalog; written back identical |
| core `devices::registry` | 26. Old DUO paired again without being deleted (stored `state`, then `outputs [1, 2]`) | `state` kept with its id, `state_l1` and `state_l2` added (3 orders); a report from endpoint 1 sets `state_l1`, never `state` |
| core `devices::registry` | 27. Measures: On/Off from endpoint 2 of a multi-output device | `state_l2` set, `state_l1` unchanged, one `device.data.updated` with key `state_l2` |
| core `devices::registry` | 28. Measures: On/Off from endpoint 3 of a device with `state_l1`, `state_l2` | ignored, nothing changed |
| core `devices::registry` | 29. Measures unchanged: single-output device, On/Off from its endpoint | `state` set, as today |
| core `devices::registry` | 30. Old stored DUO (`state` only, not paired again), report from endpoint 2 | `state` set, as today |
| core `devices::registry` | 31. Route: reports alternating from endpoints 1 and 2 of a multi-output device | route endpoint stays 1; `changes()` gives no definitions change; `nwk` still updated |
| core `devices::registry` | 32. Route unchanged: a single-output device's frame from endpoint 3 | route endpoint 3, definitions marked, as today |
| core `orders::resolve` (tests/orders.rs) | 33. Order bound to `state_l2` | command On/Off to endpoint 2, whatever the route's endpoint |
| core `orders::resolve` | 34. Order bound to `state` with route endpoint 3 | endpoint 3 (unchanged); no route: endpoint 1 |
| core `orders::resolve` | 35. Invalid value on `state_l1` | 400 `Invalid value for state` (the alias) |
| core orders end to end (tests/orders.rs, sim) | 36. Switch output 2 of the simulated DUO through `POST /equipments/:id/orders/state` | `{"success":true}`; the read-back sets `state_l2` only |
| core `equipments::propose` (tests/propose.rs) | 37. A DUO (two `light_toggle` orders, two `light_state` data) | `propose_all` gives two `light_onoff`: L1 binds `state_l1` data and order under `state`, L2 the same for `state_l2` |
| core `equipments::propose` | 38. Unchanged: ZBMINIR2, bulb, sensor, shutter, plug, button | `propose_all` gives exactly `[propose(device)]` |
| core `equipments::propose` | 39. A multi-output device with brightness | one `light_dimmable` bound to `state_l1` (data and order, `state`) and `brightness` (data and order), not `state_l2` |
| core `equipments::propose` | 40. A multi-output device with a colour | one `light_color` from the first candidate: `state_l1`, brightness, `color_temp` and `color` orders |
| core `api::devices` (tests/api.rs) | 41. `GET /devices/:id/equipment-proposal` for a DUO | `{type: light_onoff, name: "<name> L1", ...}` and `more` with one item named `<name> L2` |
| core `api::devices` | 42. The same for a single-output device | today's JSON, no `more` field |
| core `sowel_json` (tests/sowel_json.rs) | 43. A DUO serialises as Sowel's `DeviceWithDetails` | data and orders `state_l1`, `state_l2` with Sowel's fields, types and categories (what an attached Sowel reads) |
| core memory (tests/memory_worst_case.rs) | 44. `MAX_OUTPUTS` listed; equals `MAX_ORDERS` | the listing test passes; an assert ties the two |
| sim (crates/sim/tests/devices.rs) | 45. `relay-duo` answers `Simple_Desc_req` for endpoints 1, 2 and 3 | endpoint 1's and 2's clusters; endpoint 3 status `0x82` |
| sim | 46. Unchanged: a `relay` asked for endpoint 3 | today's answer (its clusters), no `0x82` |
| sim | 47. An extra endpoint `silent`, and one with `bind_refused [0x0006]` | no descriptor answer; Bind answered `0x84` for that endpoint only |
| sim `ncp` | 48. On to endpoint 2 | endpoint 2's `relay_on` true, endpoint 1's unchanged; Default Response and report from endpoint 2 |
| sim `scenario` (crates/sim/tests/scenario.rs) | 49. Report with `endpoint: 2` on a `relay-duo` | frame sent from endpoint 2 |
| sim `scenario` | 50. `endpoint` 3, 0, a string, or on a `relay` | error naming the event and the field |
| sim `memory` (crates/sim/tests/memory.rs) | 51. A memory file without the extra endpoints' state | reads as off; a saved one reads back |
| host (crates/host/tests/sim.rs) | 52. `scenarios/relay-duo.json` end to end | the device lists `state_l1` true and `state_l2` false; line `reporting: ... on/off l1, on/off l2`; `devices.json` not rewritten by the reports |
| host | 53. Unchanged: `scenarios/garage.json` | same devices, keys and lines as before |
| ui `SetupModal.test.tsx` | 54. A proposal with `more` | two name fields; "Set up" creates two equipments in the room with their bindings |
| ui `SetupModal.test.tsx` | 55. Unchanged: a proposal without `more` | one name field, one equipment (existing tests green) |
| ui `SetupModal.test.tsx` | 56. The second creation fails | the text shown; the first equipment stays |
| ui `DeviceSelector` test | 57. A selected DUO for `light_onoff` | "Pick the channel to bind" with two radio buttons `state_l1 (state_l1)`, `state_l2 (state_l2)`, the first checked; picking the second calls `onCandidateChange({id: "state_l2"})` |
| ui `DeviceSelector` test | 58. A selected DUO for `gate` | the picker with its two trigger candidates |
| ui `DeviceSelector` test | 59. A selected ZBMINIR2 (one candidate) | no picker |
| ui `bindingUtils.test.ts` | 60. `computeBindingPlan` with `candidateByDevice` `state_l2` | binds `state_l2` data and order under `state` only |
| ui `bindingUtils.test.ts` | 61. Without a choice | the first candidate (`state_l1`), as Sowel |

## Validation

- [ ] `sh scripts/validate.sh --changed` while building, `--pre-merge` before the merge
- [ ] `npm run check:bundle` under 170 KB gzip
- [ ] Agent review (`code-reviewer`) done, blocking findings fixed
- [ ] Demo seen and approved by the user (Mac, `scenarios/relay-duo.json`)
