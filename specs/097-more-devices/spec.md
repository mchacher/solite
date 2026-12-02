# Spec 097: Even more devices

## Context

Roadmap row "Even more devices" (Next), as the user scoped it on 2026-12-01: "A short list of
devices that work out of the box: a few from Schneider Electric, a few of Aqara's best sellers,
Sonoff and Legrand. That is enough." Technique: "Each device checked against its Zigbee2MQTT
definition (data, orders, reporting), the brand-specific parts added where the standard clusters
do not cover it; Tuya datapoints and the brand libraries left out". The inbox line of 2026-11-28
(Schneider Electric: Wiser, Odace) asks to measure first what the generic recognition already
covers, then add only the manufacturer-specific parts.

Today Solite recognises a device **by its clusters only** (spec 008 and after): the reporting
setup binds and configures the standard clusters the device lists (`radio/measures.rs`,
`REPORTING`), a device gets the data and orders of each cluster whose setup succeeded
(`devices/registry.rs::reporting_configured`, `devices/catalog.rs::data_for_cluster`), an alarm
device the data of its IAS zone type, a remote `action`. There is no table of models. A
manufacturer-specific ZCL frame is refused (`radio/zcl.rs::parse_attribute_report`,
`ZclError::ManufacturerSpecific`). The model and manufacturer strings are kept as sent.

This works for most Sonoff, Schneider and Legrand devices, and fails in precise ways for others:
an Aqara door sensor reports its contact on the On/Off cluster, so it is taken for a light with an
On/Off order; an Aqara sensor reports its battery only in a manufacturer-specific structure on the
Basic cluster, which is dropped; an Aqara motion sensor never reports "no motion"; a Legrand
device sends its model with a leading space (the trailing NUL bytes are already dropped).

### Method: per device, against Zigbee2MQTT

`tools/z2m-coverage` counts definitions per brand; it does not compare a definition with Solite.
For this spec each listed device's definition was read in the library the tool pins
(`zigbee-herdsman-converters` 26.135.0, `tools/z2m-coverage/node_modules`, files
`dist/devices/{sonoff,lumi,schneider_electric,legrand}.js`, `dist/lib/{lumi,ewelink,legrand}.js`,
`dist/converters/fromZigbee.js`): its `zigbeeModel` (what the device sends), its `fromZigbee`
converters (cluster, attribute, how the value is read), its `toZigbee` keys (orders), its
`configure` (which clusters are bound and reported, with which options) and its `meta`. Each was
then compared with Solite's generic path (`measures.rs::decode`, `REPORTING`, the catalog). The
tool itself is unchanged.

### The list and its coverage

Eighteen devices: six Sonoff, five Aqara, four Schneider Electric, three Legrand. "Generic" means
Solite's cluster-based path gives the device everything its Zigbee2MQTT definition gives that Sowel
uses (its data, its orders, its reporting); only a test is added. "Brand part" names what is added.

| Brand | Zigbee2MQTT model | Sent model id(s) | What Zigbee2MQTT reads and sends | Solite today | Added by this spec |
| --- | --- | --- | --- | --- | --- |
| Sonoff | SNZB-01 (button) | `WB01`, `WB-01`, `SNZB-01` | On/Off commands bound to the coordinator: Toggle `single`, On `double`, Off `long`; battery | a remote: `action` `toggle` / `on` / `off` | brand part: the three names |
| Sonoff | SNZB-02 (temperature, humidity) | `TH01`, `SNZB-02` | 0x0402, 0x0405, 0x0001 reported | generic, complete | a test |
| Sonoff | SNZB-03 (motion) | `MS01`, `MSO1`, `SNZB-03` | IAS zone (motion), battery | generic, complete | a test |
| Sonoff | SNZB-04 (contact) | `DS01`, `SNZB-04` | IAS zone (contact), battery | generic, complete | a test |
| Sonoff | ZBMINIL2 (switch, no neutral) | `ZBMINIL2` | On/Off; eWeLink's external trigger mode (a setting, not used by Sowel) | generic: `state` and its order | a test |
| Sonoff | S26R2ZB (plug) | `S26R2ZB` | On/Off | generic | a test |
| Aqara | WSDCGQ11LM (temperature, humidity, pressure) | `lumi.weather` | 0x0402, 0x0405, 0x0403 sent by the device unasked; battery voltage (tag 0x01, mV) in the Lumi structure (Basic 0xFF01), percentage from 2850 to 3000 mV; no configure | data only if the reporting setup succeeds; no battery | brand part: no setup, data from the table, the Lumi battery |
| Aqara | MCCGQ11LM (door and window) | `lumi.sensor_magnet.aq2` | contact = On/Off attribute 0 (closed); Lumi battery; no configure | taken for a light: `state` and an On/Off order | brand part: contact from On/Off, no order, Lumi battery |
| Aqara | RTCGQ11LM (motion, light) | `lumi.sensor_motion.aq2` | occupancy reported true only, false 90 s after the last (Zigbee2MQTT's timer); illuminance 0x0400 read as lux directly (not the ZCL's logarithm), and an illuminance report also means motion; Lumi battery; no configure | `motion` stays true; illuminance wrong (the logarithm); no battery | brand part: motion timeout 90 s, illuminance as lux, Lumi battery |
| Aqara | SJCGQ11LM (water leak) | `lumi.sensor_wleak.aq1` | IAS zone (water leak); Lumi battery; no configure | generic leak, only when enrolled; no battery | brand part: data from the table, Lumi battery |
| Aqara | WXKG11LM (wireless mini switch) | `lumi.sensor_switch.aq2`, `lumi.remote.b1acn01` | aq2: On/Off attribute 0x0000 true `single`, attribute 0x8000 the count (2 `double`, 3 `triple`, 4 `quadruple`); b1acn01: Multistate Input 0x0012 PresentValue 0 `hold`, 1 `single`, 2 `double`, 3 `triple`, 255 `release`; Lumi battery | taken for a light (aq2) or nothing (b1acn01) | brand part: the actions, Lumi battery |
| Schneider | CCT711119 (Wiser smart plug) | `SMARTPLUG/1` | On/Off, 0x0B04 power, 0x0702 energy | generic, complete | a test |
| Schneider | S520530W (Odace relay switch) | `NHPB/SWITCH/1` | On/Off | generic | a test |
| Schneider | WDE002960 (Odace push-button dimmer) | `NHPB/UNIDIM/1` | On/Off and Level, **on endpoint 3** (its configure binds endpoint 3) | generic only if endpoint 3 is listed first | brand part: endpoint 3 |
| Schneider | WV704R0A0902 (Wiser radiator valve) | `iTRV` | Thermostat 0x0201 (local temperature, heating setpoint 5 to 30, write); battery from the **voltage** 2500 to 3200 mV (`meta.battery.voltageToPercentage`, the percentage not trusted) | thermostat generic; battery % absent (not reported) | brand part: battery from voltage |
| Legrand | 067775/741811 (Netatmo outlet) | ` Connected outlet` + NULs | On/Off, 0x0B04 active power | generic, but the model is kept with its leading space (` Connected outlet`; the NULs are already dropped) | the model's surrounding spaces removed (for every device) |
| Legrand | 067771 (dimmer without neutral) | ` Dimmer switch w/o neutral` + NULs | On/Off and Level | generic, same leading space | the model's surrounding spaces removed |
| Legrand | 067776 (Netatmo shutter switch) | ` Shutter switch with neutral` + NULs | Window Covering lift; its Configure Reporting is sent **with Legrand's manufacturer code** 0x1021 (`legrandOptions`) | the setup sends it without the code: may be refused, then no `position` and no orders; same leading space | brand part: the code, data and orders from the table; spaces removed |

Left out of the list after reading their definitions (each to the roadmap's inbox, see Out of
scope): the Aqara smart plugs SP-EUC01 and ZNCZ04LM (their power comes through the Analog Input
cluster or Lumi's 0xFCC0 depending on the firmware, and the plug needs a manufacturer-specific write
to switch mode), the Schneider thermostats EKO07259 (a metering divisor forced by the definition,
custom clusters) and S520619 (three endpoints, setpoint polled every 20 s), the inverted firmware of
the Legrand 067776 (`067776_inverted`, told apart by its software build id).

## Goals

1. The eighteen devices of the list work out of the box: paired, each gets the data and orders its
   Zigbee2MQTT definition gives (the subset Sowel uses), named as Sowel's Zigbee2MQTT plugin names
   them, with the values Zigbee2MQTT gives, and the proposal of its type.
2. The brand-specific parts live in one small table of known models in the core (9 models) and in
   one reader of the Lumi structure; every device that is not in the table is recognised exactly as
   today, with the same radio traffic.
3. The simulated radio has each family, sending the frames the real devices send; a scenario shows
   them on the Mac.

## Out of scope

To the roadmap's inbox (one line each, added by the session on `main`):

- the Aqara smart plugs (SP-EUC01, ZNCZ04LM) and the Lumi attributes beyond the battery voltage
  (device temperature, power-outage count, trigger count, the 0xFCC0 settings);
- the Schneider wall thermostats (EKO07259, S520619) and the Wiser settings (keypad lock, display);
- the Legrand settings (dimmer mode of the 067771, LED in the dark, calibration of the 067776) and
  its inverted firmware (`067776_inverted`);
- Zigbee2MQTT's poll-control unbind of the ZBMINIL2 (see Open question 2);
- Tuya datapoints, the Philips library, an export of Zigbee2MQTT's definitions, the devices' own
  firmware updates (OTA): unchanged on the roadmap.

Not changed: the device's `name` (still `<model> <end of address>`) and `model` (as sent, cleaned),
the interface, the API's routes, the Sowel types.

## Requirements

### R1: The table of known models

A table in the core lists the models that need a brand-specific part: 9 entries, keyed by the model
id the device sends (after R2's cleaning, exact match, case included), each with Zigbee2MQTT's model
name. An entry may say:

- **given**: the clusters and the IAS zone type whose data and orders the device gets when it is
  identified, as if their reporting had been set up (catalog's `data_for_cluster`,
  `orders_for_cluster`, `data_for_zone_type`), whatever the reporting setup gives later;
- **setup**: `generic` (as today), `none` (no binding, no Configure Reporting: the device reports by
  itself; an IAS zone is still enrolled), or a manufacturer code for one cluster's Configure
  Reporting;
- **endpoint**: the endpoint that is the device's main endpoint when the device lists it;
- **battery from voltage**: a range in mV; the battery percentage is computed from the battery
  voltage, and a percentage the device reports is ignored;
- **reading**: how the model's frames are read (R4 to R7).

| Z2M model | Model ids | Given | Setup | Endpoint | Battery from voltage | Reading |
| --- | --- | --- | --- | --- | --- | --- |
| SNZB-01 | `WB01`, `WB-01`, `SNZB-01` | | generic | | | eWeLink button (R6) |
| WSDCGQ11LM | `lumi.weather` | 0x0402, 0x0405, 0x0403, 0x0001 | none | | 2850 to 3000 | |
| MCCGQ11LM | `lumi.sensor_magnet.aq2` | zone 0x0015, 0x0001 | none | | 2850 to 3000 | contact from On/Off (R5) |
| RTCGQ11LM | `lumi.sensor_motion.aq2` | 0x0406, 0x0400, 0x0001 | none | | 2850 to 3000 | Lumi motion (R7) |
| SJCGQ11LM | `lumi.sensor_wleak.aq1` | zone 0x002A, 0x0001 | none | | 2850 to 3000 | |
| WXKG11LM | `lumi.sensor_switch.aq2`, `lumi.remote.b1acn01` | action, 0x0001 | none | | 2850 to 3000 | Lumi button (R6) |
| WDE002960 | `NHPB/UNIDIM/1` | | generic | 3 | | |
| WV704R0A0902 | `iTRV` | 0x0001 | generic | | 2500 to 3200 | |
| 067776 | `Shutter switch with neutral` | 0x0102 | code 0x1021 for 0x0102 | | | |

The table is constant data in flash (no RAM), about 1 KB; each device keeps the index of its entry
(one byte, set when it is identified or loaded) so no string is compared per frame.

### R2: The model and manufacturer texts lose their surrounding spaces

The radio already drops a text's trailing NUL bytes (`radio/zcl.rs::text`, an empty text counts as
not sent). The manufacturer and model are now also kept without leading or trailing ASCII spaces:
Legrand's ` Connected outlet` followed by 14 NULs is `Connected outlet` (today ` Connected
outlet`). A text left empty counts as not sent. This applies to every device; a text with no
surrounding space is unchanged. A stored device keeps its stored text until its next identification (pairing it again),
which brings it up to date as today.

### R3: The Lumi structure (battery)

A Report Attributes of Lumi's structure is read: on the Basic cluster (0x0000) attribute 0xFF01,
type character string (0x42), or attribute 0x00F7 type octet string (0x41) on the Basic cluster
(newer firmwares, Zigbee2MQTT's `lumi_basic`) or on cluster 0xFCC0,
sent with Lumi's manufacturer code 0x115F (frame control 0x1C) or without a manufacturer code. The
structure is a list of `tag, ZCL type, value`; tag 0x01 (uint16) is the battery voltage in mV and
gives the measure `voltage`; every other tag is skipped by its type's size; a type of unknown size
ends the reading (what was read before counts). A voltage of 0 or above 5000 mV is dropped. A
manufacturer-specific frame of any other manufacturer, or any other manufacturer-specific attribute,
is still ignored. No Default Response is sent (these frames ask for none).

The device's `battery` is then computed from that voltage when its entry says "battery from
voltage" (R1): `round((clamp(mV, min, max) - min) / (max - min) * 100)`, Zigbee2MQTT's
`toPercentage`. 2950 mV on an Aqara sensor is 67 %; 3100 mV is 100 %; 2800 mV is 0 %. The same rule
gives the Wiser radiator valve's battery from its Power Configuration voltage (0x0020, in 100 mV):
29 (2900 mV) is 57 %.

### R4: No reporting setup for the Aqara sensors

A device whose entry says `setup: none` is identified as today (Basic read, descriptor), gets the
data and orders its entry gives, and gets no Bind and no Configure Reporting; an IAS zone in its
descriptor is enrolled as for any device (its data are given by the table even when the enrollment
fails). Its `reporting:` line is `reporting: <address> none (the device reports by itself)`,
followed by the enrollment's part when there is one. Data the device's descriptor would have given
and the table does not (the On/Off of a door sensor or a mini switch) are not added.

### R5: The Aqara door sensor's contact

For MCCGQ11LM, an On/Off attribute report is its contact: `contact` is true (closed) when the
attribute is 0, false (open) when it is 1, as Zigbee2MQTT's `contact: onOff === 0`. It has no
`state` data and no order. The reading applies only when the device has a `contact` data: a door
sensor paired before this version (kept as a light, with `state` and its order) keeps its `state`
following the On/Off reports as today, until it is deleted and paired again. Pairing it again
without deleting it adds `contact` next to the old `state` (data are never removed by a pairing);
both then follow the reports, and the proposal stays `light_onoff` while the order is there: the
living spec says to delete it and pair it again.

### R6: Button names

- **SNZB-01**: the remote's commands are named as Zigbee2MQTT's `ewelink_action`: Toggle `single`,
  On `double`, Off `long`. Any other command keeps its generic name.
- **WXKG11LM**: an On/Off attribute 0x0000 reported true is `single`; reported false is no action;
  attribute 0x8000 (uint8, the click count) gives `single`, `double`, `triple`, `quadruple` for 1 to
  4, nothing otherwise; a Multistate Input (0x0012) PresentValue (0x0055) gives `hold` (0),
  `single` (1), `double` (2), `triple` (3), `release` (255), nothing otherwise.

Each is the `action` data (category `action`, type text); every press is a `device.data.updated`
event, even the same one twice, as for any remote.

### R7: The Aqara motion sensor

For RTCGQ11LM:

- an Occupancy report with the occupied bit set gives `occupancy` true; a report with it clear is
  ignored (the device never sends one; Zigbee2MQTT ignores it);
- an Illuminance report gives `illuminance` equal to its MeasuredValue as lux (not the ZCL's
  `10^((v - 1) / 10000)`), and also `occupancy` true (Zigbee2MQTT's `lumi_illuminance`: the
  device sends illuminance only on motion);
- `occupancy` turns false 90 s after the last report that set it true (Zigbee2MQTT's default
  `occupancy_timeout`), with a `device.data.updated` event, as if the device had reported it; it is
  checked at most once a second, so it is at most 1 s late. After a restart, a stored `occupancy`
  true whose `lastUpdated` is more than 90 s old turns false at the first check. No timer is kept:
  the check reads the data's `lastUpdated`. An `occupancy` true with no `lastUpdated` (a date of a
  former boot taken before its clock was set, forgotten at load) turns false at the first check. A
  date taken before the box's clock was set is moved by the clock's jump with the others (as
  today), so the 90 s are counted on one clock; a `lastUpdated` later than now (the clock set back)
  counts as now, and the 90 s start again.

### R8: The Odace dimmer's endpoint

For WDE002960, when the device lists endpoint 3, endpoint 3 is its main endpoint whatever its place
in the list: its descriptor is asked there, its clusters set up there, and its orders sent there
(the route's endpoint stays 3 whatever endpoint a frame comes from, as for a two-output relay,
spec 093). A device that does not list endpoint 3 is handled as today.

### R9: The Legrand shutter's setup

For 067776, the Configure Reporting of the Window Covering cluster is sent with the
manufacturer-specific bit and Legrand's code 0x1021 (frame control 0x04, then 0x21 0x10), as
Zigbee2MQTT's `legrandOptions`; the rest of the setup is as today. Its `position` data and its
`state` and `position` orders are given by the table at identification, so the shutter can be
ordered even if the device refuses the setup (its position is then shown when it reports one).

### R10: Generic devices unchanged

A device whose model is not in the table is identified, set up, read and ordered exactly as today,
except R2's removal of surrounding spaces from its texts: same frames sent, same data, same lines,
same values (an illuminance still read with the ZCL's
logarithm, an On/Off report still `state`). The new kinds of measure the radio reads (R3, R6's
click count and Multistate Input, R7's raw illuminance) give no data to a device that is not in the
table, except the Lumi voltage, which goes to a `voltage` data the device already has.

## Living spec delta

### docs/living-spec/README.md, "Pairs a device"

- Changed: "a device that joins is shown with its address, then with the manufacturer and model it
  sends" → "... it sends, without trailing NUL bytes and surrounding spaces (Legrand sends ` Connected
  outlet` and 14 NULs: `Connected outlet`)" (the NULs were already dropped; the spaces are new).
- New, after the reporting paragraph: "A model of the table of known devices (see "Works out of the
  box with these devices") may change the setup: the Aqara sensors get no binding and no Configure
  Reporting (`reporting: <address> none (the device reports by itself)`, then the enrollment's part
  for the leak sensor); the Legrand shutter's Window Covering is configured with Legrand's
  manufacturer code 0x1021; the Odace dimmer is set up on its endpoint 3."

### docs/living-spec/README.md, "Shows the measures"

- Changed: "Measures are read from the standard Zigbee clusters, without a device definition" →
  "Measures are read from the standard Zigbee clusters, without a device definition, and from
  Lumi's structure (the battery voltage of Aqara devices, tag 0x01 of Basic 0xFF01, Basic 0x00F7 or
  0xFCC0 0x00F7, with or without Lumi's manufacturer code 0x115F; any other manufacturer-specific frame is
  ignored)". New line example: `0x00158D0001234567 voltage 2.95 V`.
- New: "`--listen` shows what the radio reads, before the model's reading: an Aqara door sensor
  shows `light_state on` when it opens; its device data (below) say `contact false`."

### docs/living-spec/README.md, "Keeps devices, in Sowel's format"

- Changed: "The names of a model's own buttons (`single`, `double`...) are not known." → "The names
  of a model's own buttons are known for the models of the table (below); for any other remote they
  are not."
- New: "A device of the table gets, when it is identified, the data and orders its entry gives (see
  "Works out of the box with these devices"); a device of the table paired before this version keeps
  its data, read as before, until it is deleted and paired again (pairing it again without deleting
  it adds the table's data next to the old ones)."

### docs/living-spec/README.md, new section "Works out of the box with these devices" (after "Keeps devices")

- The eighteen devices of the list, by brand, with their model id and what they give (data, orders,
  equipment proposed), each checked against its Zigbee2MQTT definition (`zigbee-herdsman-converters`
  26.135.0).
- The table of known models (R1's table, its parts in business words): Aqara sensors report by
  themselves, battery from the Lumi structure's voltage (2850 to 3000 mV); door sensor's contact
  from On/Off; motion sensor's 90 s timeout and lux; mini switch's and SNZB-01's button names; Wiser
  valve's battery from its voltage (2500 to 3200 mV); Odace dimmer on endpoint 3; Legrand shutter's
  setup with code 0x1021, its data and orders given at identification.
- "Any other device is recognised by its standard clusters, as described above."

### docs/living-spec/README.md, "Runs without the dongle"

- New rows of the kinds' table: `lumi-weather`, `lumi-contact`, `lumi-motion`, `lumi-leak`,
  `lumi-button`, `radiator-valve`, `odace-dimmer`, `legrand-shutter` (identity, clusters, what each
  sends: see architecture.md, "Simulator").
- New shipped scenario: `scenarios/brands.json` (one device of each brand-specific family and the
  generic ones under their real identities).

### No longer true

- `docs/living-spec/README.md` line ~376: "Measures are read from the standard Zigbee clusters,
  without a device definition" → as above.
- `docs/living-spec/README.md` line ~462: "The names of a model's own buttons (`single`,
  `double`...) are not known." → as above.
- `docs/architecture.md` line 39 (Core): "the generic reading of the standard clusters' measures
  (`measures.rs`)" → "... (`measures.rs`), Lumi's structure (`lumi.rs`)", and the Devices block gains
  the table of known models (`devices/known.rs`).
- `crates/core/src/radio/measures.rs` module comment "generically, from the standard Zigbee
  clusters: no device definition" → adds "the model's own reading is the device registry's
  (`devices/known.rs`)".
- Searched, none found: "lumi", "Aqara", "Legrand", "Schneider", "known model" in
  `docs/living-spec/`, `README.md`, `CLAUDE.md`, `.claude/skills/`.

## Acceptance criteria

- [x] Each of the 18 devices, simulated with the frames the real device sends (`scenarios/brands.json`
      and the tests), gets exactly the data and orders of the coverage table, with the values of
      R3 to R7, and the proposal: sensor (the five sensors), button (SNZB-01, WXKG11LM),
      light_onoff (ZBMINIL2, S26R2ZB, S520530W, Wiser plug, Legrand outlet), light_dimmable (Odace
      dimmer, Legrand 067771), thermostat (Wiser valve), shutter (Legrand 067776).
- [x] An Aqara door sensor that opens shows `contact` false and is proposed as a sensor, never as a
      light; it has no order.
- [x] An Aqara motion sensor's `occupancy` goes back to false 90 s of real (wall-clock) time after its last
      report, as the sensor does: `--speed` does not shorten it.
- [x] Aqara sensors show a battery percentage from their Lumi structure; no Bind and no Configure
      Reporting is sent to them.
- [x] The Legrand devices show `Connected outlet`, `Dimmer switch w/o neutral`, `Shutter switch with
      neutral` as their model.
- [x] Every existing test passes unchanged (the generic path, R10), and a device with an unknown
      model and the same clusters as a table model behaves as today.
- [x] The firmware images build; the box image grows by at most 16 KB: `validate.sh`'s size line on
      `main` just before this branch is rebased for its merge (after spec 095 if it merged first),
      against the same line on the rebased branch.

## Edge cases

- A Lumi structure cut short, with a type of unknown size, or with no tag 0x01: the tags read
  before count; no voltage, nothing else.
- A Lumi voltage of 0 or above 5000 mV: dropped. Below the range: battery 0 %; above: 100 %.
- A Lumi structure from a device not in the table: its voltage goes to its `voltage` data if it has
  one (from a Power Configuration setup); no battery percentage computed.
- A manufacturer-specific frame of another manufacturer (Legrand 0x1021, Schneider 0x105E):
  ignored, as today.
- A model of the table whose text differs (another case, a firmware's other id): not in the table,
  handled as today.
- WXKG11LM: a click count of 0 or above 4, a PresentValue not in the list, an On/Off false: no
  action, no event.
- RTCGQ11LM: a second motion within 90 s pushes the return to false; an occupancy report with the
  bit clear is ignored; a stored `occupancy` true after a restart turns false at the first check
  when older than 90 s; a device deleted before the 90 s: nothing.
- RTCGQ11LM lists an IAS zone in its descriptor: it is enrolled as any device; its data are the
  table's, none duplicated.
- SJCGQ11LM whose enrollment fails or stays unconfirmed: `water_leak` is there (from the table); its
  zone notifications are applied (they arrive enrolled or not).
- Wiser valve: a battery percentage report (0x0021) is ignored; a voltage of 0xFF is dropped (as
  today).
- Odace dimmer listing endpoints 21 then 3: endpoint 3 is main; listing no 3: as today.
- Legrand shutter refusing the setup even with the code: `reporting: <address> failed:
  shutter_position`, tried once more when it next speaks (as today); its orders work, from the
  table.
- A device of the table paired before this version (a door sensor kept as a light): keeps its data
  and its order, its `state` still following the reports (R5), until deleted and paired again (said
  in the living spec); paired again without deleting, it has both `state` and `contact`.
- The table's data count is at most 5 per device (under `MAX_DATA`, 8) and its orders at most 2
  (under `MAX_ORDERS`, 4).
- A model text that is only spaces (and NULs): no model (`unknown`), as a device that sends none.
- A stored device whose stored model has surrounding spaces: its stored text stays until its next
  identification, which replaces it with the cleaned one (the identification's text always wins,
  as today); its table entry is looked up on the cleaned text at load.

## Sowel contract

No new type, field or event. The data keys, categories and types are Sowel's Zigbee2MQTT plugin's
(`mchacher/sowel-plugin-zigbee2mqtt`, origin/main f2c78fa, `src/z2m-parser.ts`,
`PROPERTY_TO_CATEGORY`): `battery` (battery, %), `voltage` (voltage, mV), `contact`
(contact_door), `occupancy` (motion), `illuminance` (luminosity), `water_leak` (water_leak),
`action` (action, text), `position` (shutter_position), as already in Solite's catalog
(`devices/catalog.rs`). The `action` values are Zigbee2MQTT's (`dist/lib/lumi.js`
`lumi_action_multistate` and the WXKG11LM branch of `lumi_action`; `dist/converters/fromZigbee.js`
`ewelink_action`), which is what a Sowel user of these devices already sees. `src/shared/types.ts`
of Sowel is unchanged; `crates/core/tests/sowel_contract.rs` needs no change.

## Decided in autonomy

The user was asleep; each choice is recorded here.

1. **Eighteen devices**, above the 12 to 16 asked: ten of them need nothing but a test, and leaving
   them out of the list would hide that they work.
2. **Left out**: the Aqara plugs and the Schneider wall thermostats (see the list), each needing a
   larger brand part than the rest; to the inbox.
3. **A table in the core, only for the models with a brand part** (9 entries); a generic device has
   no entry. Not a generated export of Zigbee2MQTT's definitions (out of scope by the user's words).
4. **Lumi structure: the battery voltage only** (tag 0x01). The other tags are either duplicates of
   standard reports (temperature, humidity, contact) or values Sowel does not use.
5. **No reporting setup for the five Aqara sensors**, as Zigbee2MQTT (their definitions have no
   `configure`); their data come from the table.
6. **Motion timeout 90 s**, Zigbee2MQTT's default, not a setting.
7. **Zigbee2MQTT's names and ranges** for the actions and the battery voltages (`meta`).
8. **Surrounding spaces removed for every device** (not only Legrand's): a surrounding space is
   never meaningful (trailing NULs were already dropped).
9. **Legrand shutter**: the manufacturer code on its Configure Reporting, plus its data and orders
   from the table, so it can be ordered even if the setup is refused. Its inverted firmware is left
   out.
10. **ZBMINIL2 generic**: Zigbee2MQTT unbinds its Poll Control so it polls faster; Solite never binds
    it, and whether the device binds it itself is not known (Open question 2).
11. **`--listen` shows the radio's reading**, not the model's (it has no device store); the device's
    data carry the model's.
12. **Name and model unchanged**: a device keeps `<model id> <end of address>` as name (`lumi.weather
    4567`); Zigbee2MQTT's model name is not shown.
13. **The Legrand 067771's dimmer mode is not written**: it dims in the mode it has (Open question 3).
14. **The Odace dimmer's endpoint 3 is pinned**, from its definition's `configure` (endpoint 3), so
    the order of its endpoint list does not matter.
15. **A device paired before keeps its data until paired again**, as for the earlier
    recognition changes (colour bulbs, alarm devices): no migration.
16. **The Wiser valve's battery data given by the table** (0x0001), so it is there even if the
    valve refuses its Power Configuration setup as a whole (the spec reviewer's question 1, its
    proposed default).
17. **The Legrand shutter's `position` may stay empty** until the shutter reports one, if it
    refuses the setup: its orders matter more than its position (the reviewer's question 2).
18. **A decision D122** (D121 is spec 096's; the next free number if it moves at merge) records the table: "Brand-specific parts
    live in a table of known models in the core, beside the generic recognition, one entry per model
    that needs one, checked against Zigbee2MQTT's definition".

## Open questions

1. Which of the eighteen devices does the user own, for a check on the box after the merge (no
   flash tonight)?
2. ZBMINIL2: are its orders slow under Solite (Zigbee2MQTT unbinds its Poll Control for that)? To
   check with a real one; if so, a one-line follow-up.
3. Legrand 067771: does it dim out of the box, or does it need its mode set to `dimmer_on` (a Legrand
   manufacturer-specific write, left out)?
4. Legrand 067776: does it refuse a Configure Reporting without its code (the reason Zigbee2MQTT
   sends one)? The spec sends the code either way.

## How the user will check it

On the Mac, without the dongle:
`cargo run -p solite-host -- --sim scenarios/brands.json --serve --speed 10`, then the interface on
`:8080`: the devices page lists the Aqara sensors with their battery, temperature, humidity,
pressure, contact, motion and leak; the motion goes back to "no motion" 90 s of real time, whatever the speed, after
the last; the mini switch and the SNZB-01 show `single`, `double`... as they are pressed; the
Legrand devices show their clean model; picking a room for each proposes the type of the acceptance
criteria; the Wiser valve's setpoint can be changed and shows its battery; the Legrand shutter
moves. With real devices: when the user has them, after the merge, on the box (no flash tonight).

## Changed at the merge (2026-12-02)

Merged after spec 096, the engine's worst case went 9 B over its 1 MiB ceiling. The per-device
index of the table (one byte per device, R1 and architecture's `DeviceWithDetails::known`) is
gone: the entry is looked up from the cleaned model text when it is used (a few string compares of
the 9 entries, on identification, at load and per frame of a known device), which keeps the
paired-before rule (`known_at_load`) unchanged. The worst case is 1,048,268 B (308 B under the
ceiling); spec 098 gives room back. Where this file and `architecture.md` speak of the index, read
this section.
