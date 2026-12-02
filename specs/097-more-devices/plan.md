# Plan: Spec 097

Effort by risk (docs/agents.md): radio decoding and pairing change, no memory, firmware or
security risk beyond the flash size: a Sonnet implementer with the brief naming the files of
architecture.md, a Sonnet review of the diff, plus the image size read before and after.

## Steps

- [x] 1. Living spec updated (`docs/living-spec/README.md`: the four sections and the new one of the
      delta), `docs/architecture.md` (Core: `lumi.rs`; Devices: `known.rs`), D122 in
      `docs/decisions.md`; the inbox lines of "Out of scope" added on `main` by the session
- [x] 2. Types of the core: `Action::Named`; `Known`, `KnownSetup`, `Reading`, `KNOWN` (9 entries of
      spec R1), `find`; `DeviceWithDetails::known`
- [x] 3. Radio: text cleaning (R2); `lumi.rs` (R3); `luminosity_raw`, `clicks`, `multistate` in
      `decode`, hidden in `lines`; manufacturer code in `configure_reporting_request`
- [x] 4. Coordinator: table at identification, `setup: none`, endpoint first, the code, the line
- [x] 5. Registry: `known::read` (R3, R5 to R7), table data at `identified`, `known` at load, route pin,
      `expire_motion`; engine call once a second
- [x] 6. Simulator: the eight kinds, Lumi frames, refusals and counters; `scenarios/brands.json`
- [x] 7. Adapters: host and firmware need no code of their own (the radio and the registry are the
      core's); checked by the builds. API and interface: not applicable (no route, no screen
      changes; the data show as any device's)
- [x] 8. Validation: `sh scripts/validate.sh --pre-merge`; the box image's size line before (main) and
      after, growth at most 16 KB
- [x] 9. Demo on the Mac with `scenarios/brands.json`, screenshots of the devices page and of the
      proposals

## Test plan

Frames are written as bytes in the tests, as the real devices send them (Zigbee2MQTT's definitions
and the ZCL); `xx` is the transaction number. Lumi structure example used below, a `lumi.weather` at
2950 mV, 21.50 °C, 50.00 %, 1011.96 hPa (22 bytes of structure):
`1C 5F 11 xx 0A 01 FF 42 16 01 21 86 0B 64 29 66 08 65 21 88 13 66 2B 4C 8B 01 00 0A 21 00 00`.

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| core `devices::known` (tests/known_devices.rs) | 1. `find` on each of the 12 model ids | its entry; Zigbee2MQTT model as in R1's table |
| core `devices::known` | 2. `find` on `lumi.Weather`, `lumi.weather ` (not cleaned), `TH01`, `` | `None` |
| core `devices::known` | 3. Voltage rule, Aqara range: 2950, 3100, 2800, 2850, 3000 mV | 67, 100, 0, 0, 100 % |
| core `devices::known` | 4. Voltage rule, Wiser range: 2900, 2500, 3300 mV | 57, 0, 100 % |
| core `devices::known` | 5. `read` with `battery_mv`: a `battery 80` and a `voltage 2.95 V` (2950 mV) | `battery 80` dropped; `voltage` kept; `battery 67` added |
| core `devices::known` | 6. `read` EwelinkButton: Toggle, On, Off, StepUp | `single`, `double`, `long`, `brightness_step_up` |
| core `devices::known` | 7. `read` LumiContact: `light_state false`, `light_state true` | `alarm false`, `alarm true` |
| core `devices::known` | 8. `read` LumiMotion: `motion true`; `motion false`; `luminosity 1` + `luminosity_raw 23` | `motion true`; nothing; `luminosity 23` and `motion true` |
| core `devices::known` | 9. `read` LumiButton: `light_state true`, `light_state false`, `clicks 1..4`, `clicks 0`, `clicks 5`, `multistate 0/1/2/3/255`, `multistate 4` | `single`; nothing; `single`..`quadruple`; nothing; nothing; `hold`, `single`, `double`, `triple`, `release`; nothing |
| core `devices::known` | 10. The table's bounds | every entry's `given` + `zone` gives at most 5 data and 2 orders; every id is at most 32 characters, cleaned (no NUL, no surrounding space) |
| core `radio::lumi` (tests/known_devices.rs) | 11. Nominal: the `lumi.weather` frame above | one measure `voltage` 2.95 V, `device_value` 2950 |
| core `radio::lumi` | 12. The same structure with frame control 0x18 (no manufacturer code) | the same measure |
| core `radio::lumi` | 13. Cluster 0xFCC0, attribute 0x00F7, type 0x41, with tag 0x01; the same on the Basic cluster (0x0000, 0x00F7, 0x41) | `voltage`; `voltage` |
| core `radio::lumi` | 14. Manufacturer code 0x1021 (Legrand) or 0x105E (Schneider) with the same bytes | no measure |
| core `radio::lumi` | 15. Structure without tag 0x01; tag 0x01 after a tag of type 0x48 (unknown size); structure cut in the middle of a value; length byte past the frame | no measure; no measure; the tags before the cut count (no voltage if 0x01 was cut); no measure, no panic |
| core `radio::lumi` | 16. Tag 0x01 = 0 mV and 5001 mV | no measure |
| core `radio::lumi` | 17. A Basic report of another attribute (0x0005, the model, type 0x42) | no measure |
| core `radio::lumi` | 17b. A structure whose tags are all unknown but of known types (0x04 uint16, 0x05 uint16, 0x06 uint40, 0x0A uint16, 0x64 int16) | no measure, the whole structure walked without error |
| core `radio::zcl` (tests/zcl.rs) | 18. Read Attributes response with ` Connected outlet` + 14 NULs (new: the leading space); `lumi.weather`; `TH01` + 3 NULs (already passes today); spaces and NULs only | `Connected outlet`; `lumi.weather`; `TH01`; `None` |
| core `radio::zcl` | 19. `configure_reporting_request` with code 0x1021; without | frame control 0x04 then `21 10` before the tsn; without: the bytes of today, byte for byte |
| core `radio::measures` (tests/measures.rs) | 20. `from_records` on an Illuminance report raw 23 (`18 xx 0A 00 00 21 17 00`); `decode` on the same record | `luminosity 1 lx` (as today) then `luminosity_raw 23`; `decode` still gives the one `luminosity` (its signature unchanged); `lines` shows only `luminosity` |
| core `radio::measures` | 21. On/Off 0x8000 uint8 2 (`18 xx 0A 00 80 20 02`); Multistate 0x0055 uint16 1 (`18 xx 0A 55 00 21 01 00`) | `clicks 2`; `multistate 1`; neither in `lines` |
| core `radio::coordinator` (tests/coordinator.rs) | 22. Pairing a `lumi.weather` (setup none) | Basic read, descriptor asked, **no** Bind_req, **no** Configure Reporting sent; line `reporting: <address> none (the device reports by itself)`; the event of the reporting carries no cluster |
| core `radio::coordinator` | 23. Pairing a `lumi.sensor_wleak.aq1` | no Bind, no Configure; the enrollment runs; line `reporting: <address> none (the device reports by itself), enrolled (water_leak)` |
| core `radio::coordinator` | 24. Pairing the Legrand shutter | the Window Covering Configure Reporting carries frame control 0x04 and code 0x1021; its Bind as today |
| core `radio::coordinator` | 25. Pairing the Odace dimmer listing endpoints 21 then 3 | descriptor of 3 asked first; On/Off and Level set up on endpoint 3; the descriptor of 21 asked (spec 093's check) and no output found; `main_endpoint` 3 |
| core `radio::coordinator` | 26. A device of model `NHPB/UNIDIM/1` listing only endpoint 1 | as today, on endpoint 1 |
| core `radio::coordinator` | 27. Unchanged: an unknown model with the clusters of `lumi.sensor_magnet.aq2` (0x0000, 0x0003, 0xFFFF, 0x0006) | Bind and Configure Reporting of On/Off as today; line as today |
| core `radio::coordinator` | 28. The `lumi.weather` structure frame received | a `MeasureEvent` with `voltage 2.95 V`; no Default Response sent (disable bit set) |
| core `radio::coordinator` | 29. A Legrand-coded manufacturer-specific report on Basic | no event, as today |
| core `devices::registry` (tests/devices.rs) | 30. `identified` with `lumi.weather` | data `temperature`, `humidity`, `pressure`, `battery`, `voltage`, in the catalog's order; no order; `known` set |
| core `devices::registry` | 31. `identified` with `lumi.sensor_magnet.aq2`, then an On/Off report 1, then 0 | data `contact`, `battery`, `voltage`; no `state`, no order; `contact` false, then true; two `device.data.updated` |
| core `devices::registry` | 32. `identified` with `lumi.sensor_wleak.aq1`, enrollment failed, then a zone notification with alarm 1 | `water_leak` present; true |
| core `devices::registry` | 33. `identified` with `lumi.sensor_switch.aq2`, reports On/Off true, 0x8000 = 2, On/Off false | `action` `single`, `double`; nothing for false; each press an event, the same one twice too |
| core `devices::registry` | 34. `lumi.remote.b1acn01`, Multistate 0, 255, 2 | `hold`, `release`, `double` |
| core `devices::registry` | 35. SNZB-01 (`WB01`) remote Toggle, On, Off | `single`, `double`, `long` |
| core `devices::registry` | 36. `lumi.sensor_motion.aq2`: illuminance raw 150 | `illuminance` 150, `occupancy` true |
| core `devices::registry` | 37. `expire_motion`: occupancy true set at t; at t + 89 s; at t + 90 s + 1 ms; again later | nothing; nothing; false with one event; nothing more |
| core `devices::registry` | 38. `expire_motion`: a second motion at t + 60 s | false only at t + 150 s |
| core `devices::registry` | 39. `expire_motion` after load: stored `occupancy` true, `lastUpdated` 10 minutes old | false at the first call, one event |
| core `devices::registry` | 39b. `expire_motion`: stored `occupancy` true with no `lastUpdated` (forgotten at load); `occupancy` true with `lastUpdated` 30 s after `now` (clock set back) | false at the first call; untouched until 90 s after that `lastUpdated` |
| core `devices::registry` | 40. `expire_motion` on a generic motion sensor (SNZB-03) with occupancy true for an hour | untouched |
| core `devices::registry` | 41. iTRV: Power Configuration voltage 29 (2900 mV), then a percentage report 200 | `voltage` 2900, `battery` 57; the percentage ignored |
| core `devices::registry` | 41b. iTRV identified, its Power Configuration setup refused as a whole | `battery` and `voltage` present (from the table), `local_temperature` and `setpoint` from the thermostat's setup |
| core `devices::registry` | 42. Legrand shutter identified (cleaned model), its setup then refused | `position` data, `state` and `position` orders present |
| core `devices::registry` | 43. Odace dimmer: a frame from endpoint 21 after setup | route endpoint stays 3 |
| core `devices::registry` | 44. Load: `devices.json` with a `lumi.weather` device | `known` set; its next structure frame gives `battery` |
| core `devices::registry` | 45. A device paired before (a `lumi.sensor_magnet.aq2` with `state` and its order in `devices.json`), On/Off reports 1 then 0 | data and order kept; `state` on then off, as today (no `contact` data: `LumiContact` not applied) |
| core `devices::registry` | 45b. The same device paired again without being deleted, then an On/Off report 1 | `contact` added next to `state` and its order; `contact` false and `state` on; proposal `light_onoff` (documented: delete and pair again) |
| core `devices::registry` | 46. Unchanged: an unknown model receiving `luminosity_raw`, `clicks`, `multistate`, a Lumi `voltage` with no `voltage` data | no data added, no value changed |
| core `devices::registry` | 47. Unchanged: a generic illuminance sensor | `illuminance` from the logarithm, as today |
| core `equipments::propose` (tests/proposals.rs) | 48. Each of the 18 devices after its scenario | the proposal type of the acceptance criteria |
| core `engine` (tests/engine.rs) | 49. A motion sensor's expiry inside the loop | `device.data.updated` with `occupancy` false emitted to the live socket and the recipes, at most 1 s after 90 s; `recompute` run |
| sim (crates/sim/tests/devices.rs) | 50. Each new kind: identity, clusters, endpoints, frames sent for each report field | the bytes of the test plan's frames; `lumi-weather`'s Bind and Configure counters at 0 after pairing |
| sim (crates/sim/tests/scenario.rs) | 51. New kind names and their report fields; a field not allowed for a kind; a model with `\u0000` | parsed; the error names the device and field; kept, at most 32 characters |
| host (crates/host/tests/sim.rs) | 52. `--sim scenarios/brands.json --serve` end to end | the 18 devices with the data of the coverage table, their values after the scenario, the motion back to false; the Legrand models cleaned |
| all | 53. Existing behaviour unchanged | every existing test passes without being edited (`validate.sh --pre-merge`) |

## Validation

- [x] Validate command green (`sh scripts/validate.sh --pre-merge`)
- [x] Box image growth at most 16 KB (size line of `main` just before the rebase for the merge, after spec 095 if merged, against the rebased branch)
- [x] Agent review done, blocking findings fixed (Opus: 3 blocking and 4 should fix, all fixed; re-review of the fix diff clean)
- [ ] Demo seen and approved by the user (the Mac demo with `scenarios/brands.json` ran on 2026-12-02 in the night run the user delegated, merge granted; the user sees it and checks the devices they own later)
