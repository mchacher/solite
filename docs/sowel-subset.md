# Sowel subset

What Solite has of Sowel's model and API, and why; and the names it has that Sowel does not, each
kept by a decision. Solite is a subset of Sowel: what it has is Sowel's (names, values,
semantics, JSON; Sowel's `src/shared/types.ts` wins), and what is outside the subset is refused
or kept untouched (decision D43).

`crates/core/tests/sowel_contract.rs` reads this file: the first column of each table below must
list exactly what the code has, and every name of Solite outside Sowel must be in
**Deviations**. It compares Solite with `contract/sowel-snapshot.json` (taken from Sowel's
repository) and, when it is present, with Sowel's repository itself (`SOWEL_REPO`, else
`../sowel`). The JSON fields of devices, zones, the zone aggregation, equipments, bindings and
recipes are checked against Sowel's interfaces (`ComputedDataEntry` among them) from the API's
real answers; they need no table.
Solite has 31 of Sowel's equipment types, each accepted, stored and served, and Sowel's optional
equipment fields are kept; the types and fields it does not have are listed in **Left out**, the
names Sowel renamed in **Former names**, what a type binds otherwise in **Contract differences**.

The same test holds the device catalog to Sowel's category table (`src/shared/category-table.ts`,
in the snapshot): each category's accepted types, its unit, what `true` says and what a quantity
counts. A unit kept apart is a row of **Meaning deviations**. The `generic` data are told apart by
their key, as Sowel reads them: `tamper` and `battery_low` booleans without unit, `energy_total` a
number in kWh, `power_factor` a number without unit.

To rewrite the snapshot after Sowel moved: `SOWEL_SNAPSHOT=write cargo test -p solite-core
--features script-recipes --test sowel_contract` with Sowel's repository beside this one. The
`Sowel contract` workflow runs the test every night, and by hand, against Sowel's `main` with `SOWEL_STRICT=1`:
any difference from the snapshot fails it, named.

## Data categories

The categories the device catalog gives a device's data (Sowel's `DataCategory`).

| Category | Why |
| -------- | --- |
| `temperature` | Temperature cluster (0x0402); a thermostat's LocalTemperature (Thermostat 0x0201), key `local_temperature` |
| `humidity` | Humidity cluster (0x0405) |
| `pressure` | Pressure cluster (0x0403) |
| `luminosity` | Illuminance cluster (0x0400) |
| `motion` | Occupancy cluster (0x0406) and IAS motion zones |
| `contact_door` | IAS contact zones, and the On/Off attribute of an Aqara door sensor (table of known models) (Sowel's Zigbee2MQTT plugin gives `contact` this category) |
| `water_leak` | IAS water leak zones |
| `smoke` | IAS fire zones |
| `on_off_state` | On/off cluster (0x0006) |
| `light_brightness` | Level cluster (0x0008) |
| `light_color_temp` | Color Control cluster (0x0300), colour temperature in mireds |
| `light_color` | Color Control cluster (0x0300), the `color` object (type `json`) |
| `battery` | Power configuration cluster (0x0001), percentage; computed from a battery voltage for the models of the table of known models (Aqara sensors, Wiser valve) |
| `voltage` | Power configuration cluster (0x0001) or Lumi's structure (Aqara devices), a battery's voltage in mV; Electrical Measurement cluster (0x0B04) RMSVoltage, the mains' in V (one `voltage` per device, the mains' when it has both) |
| `action` | A remote's On/Off (0x0006), Level (0x0008) and Scenes (0x0005) commands, the command's generic name, or the model's own name (`single`, `double`, `long`, `hold`...) for the models of the table of known models, read also from an Aqara switch's On/Off 0x8000 and Multistate Input 0x0012 reports (type `text`) |
| `power` | Electrical Measurement cluster (0x0B04) ActivePower, else Metering (0x0702) InstantaneousDemand, in W |
| `energy` | The Wh used since the previous report, made from the Metering cluster (0x0702) CurrentSummationDelivered as Sowel's Zigbee2MQTT plugin does (`MAX_DELTA_WH` 10,000) |
| `current` | Electrical Measurement cluster (0x0B04) RMSCurrent, in A |
| `shutter_position` | Window Covering cluster (0x0102) CurrentPositionLiftPercentage, as `100 - lift` (100 open), in % |
| `setpoint` | Thermostat cluster (0x0201) OccupiedHeatingSetpoint, in °C |
| `generic` | IAS zone flags (`tamper`, `battery_low`), `energy_total` (the Metering counter, kWh) and `power_factor` (PowerFactor `0x0510`, 0 to 1) |
| `opening_state` | Virtual: a gate's `state` binding and a pool cover's `cover_state`, derived on read (see "Virtual data bindings") |

A data binding also takes, without any device of the box declaring them, `temperature_water`,
`temperature_soil`, `temperature_other`, `humidity_soil`, `humidity_other`, `temperature_outdoor`,
`temperature_device` and `humidity_outdoor` (Sowel's spec 245, D149): the binding's category is
worked out on read from the owner's choice, the equipment's type (a water heater's or a pool heat
pump's `temperature` is `temperature_water`, an EV charger's `temperature_device`), a `setpoint`
alias and the data's key, and the device data keeps the category it declares. Sowel writes the
corrected category on the device data and repairs its stored overrides at each start.

Differences from Sowel's Zigbee2MQTT plugin (D117): `energy_total` has 3 decimals of kWh where the
plugin passes the counter through (the box's baseline is the rounded stored value, so the deltas
never drift); `voltage` and `power_factor` exist only after a first valid reading; the data are made
from the standard clusters, not from Zigbee2MQTT's exposes. The box's `power_factor` is a number of
0 to 1 (what Sowel's electrical panel formats), not the percentage of Sowel's PJ-1203A handler.

## Order categories

The categories of a device's orders (Sowel's `OrderCategory`).

| Category | Why |
| -------- | --- |
| `toggle_power` | On/off cluster: on, off, toggle |
| `set_brightness` | Level cluster: move to level |
| `set_color_temp` | Color Control cluster: move to color temperature |
| `set_color` | Color Control cluster: move to color, move to hue and saturation |
| `shutter_move` | Window Covering cluster (0x0102): `OPEN` (up), `CLOSE` (down), `STOP` (type `text`) |
| `set_shutter_position` | Window Covering cluster: go to lift percentage `100 - value`, 0 to 100 (100 open) |
| `set_setpoint` | Thermostat cluster (0x0201): write OccupiedHeatingSetpoint, 5 to 30 °C |

## Events

The events Solite sends on `/ws` (Sowel's `EngineEvent`); the others are not sent (D18).

| Event | Why |
| ----- | --- |
| `device.discovered` | A device joined |
| `device.updated` | A device renamed or moved to a zone, the whole device (Solite's own, D129: the Sowel the box is attached to mirrors the name from it) |
| `device.removed` | A device deleted |
| `device.status_changed` | Online, offline |
| `device.data.updated` | A measure |
| `zone.created` | Zone routes |
| `zone.updated` | Zone routes |
| `zone.removed` | Zone routes |
| `zone.data.changed` | Zone aggregation |
| `mode.created` | Mode routes |
| `mode.updated` | Mode routes, a mode moved into a group |
| `mode.removed` | Mode routes |
| `mode.activated` | Mode routes |
| `mode.deactivated` | Mode routes, a mode switched off by its group |
| `equipment.created` | Equipment routes |
| `equipment.updated` | Equipment routes, bindings |
| `equipment.removed` | Equipment routes |
| `equipment.data.changed` | A bound measure |
| `equipment.status.changed` | Equipment status |
| `equipment.order.executed` | An order answered; the steps of a ventilation's `speed` carry `partOf`, a summary `composite` (spec 094) |
| `equipment.order.failed` | An order failed (never sent again, see "Deviations") |
| `recipe.instance.created` | Recipe routes |
| `recipe.instance.removed` | Recipe routes |
| `recipe.instance.started` | Recipe routes |
| `recipe.instance.stopped` | Recipe routes |
| `recipe.instance.state.changed` | A recipe instance's state |
| `recipe.instance.error` | A recipe that cannot run |
| `settings.changed` | Settings routes |
| `sunlight.changed` | Sun times on the root zone |
| `system.sowel.changed` | The box was attached to a Sowel or detached (Solite's own, D91) |
| `system.update.available` | A check found a release the box can install (`current`, `latest`, `releaseUrl`; D92) |
| `system.update.progress` | A step of an update being installed, about every 10 % (`step`, `message`; D92) |
| `system.update.error` | An update attempt failed (`error`, `operation: "update"`; D92) |

## Settings keys

| Key | Why |
| --- | --- |
| `home.name` | The home's name (Sowel's interface writes it) |
| `home.latitude` | Sun times |
| `home.longitude` | Sun times |
| `home.timezone` | Local time (Sowel's global key; D41, D44) |
| `home.sunriseOffset` | The `motion-light` script's "Inactive during day" |
| `home.sunsetOffset` | The `motion-light` script's "Inactive during day" |
| `update.manifestUrl` | Where the box reads the latest release's manifest (Solite's own, D67) |
| `update.autoCheck` | The automatic check (release and recipe catalogue), every hour, on unless `"false"` (Solite's own, D67, D133) |
| `recipes.catalogue` | Where the box reads the catalogue of script recipes (Solite's own, D78) |

## Routes

The routes of `api::ROUTES` and the three of `portal::ROUTES` (the host and the box also serve `GET /ws`, Sowel's, and the
interface's files).

| Route | Why |
| ----- | --- |
| `GET /api/v1/devices` | Devices |
| `GET /api/v1/devices/:id` | Devices |
| `GET /api/v1/devices/:id/equipment-proposal` | The equipment a device suggests (deviation, D90; the answer may carry `more`, spec 093, and `otherTypes` on a `switch`, spec 118) |
| `PUT /api/v1/devices/:id` | Devices |
| `DELETE /api/v1/devices/:id` | Devices |
| `GET /api/v1/zones` | Zones |
| `POST /api/v1/zones` | Zones |
| `GET /api/v1/zones/aggregation` | Zone aggregation |
| `GET /api/v1/zones/:id` | Zones |
| `GET /api/v1/zones/:id/recipe-proposals` | The recipes that fit a room (deviation, D90) |
| `PUT /api/v1/zones/:id` | Zones |
| `DELETE /api/v1/zones/:id` | Zones |
| `GET /api/v1/modes` | Modes |
| `POST /api/v1/modes` | Modes |
| `GET /api/v1/modes/:id` | Modes |
| `PUT /api/v1/modes/:id` | Modes |
| `DELETE /api/v1/modes/:id` | Modes |
| `POST /api/v1/modes/:id/activate` | Modes |
| `POST /api/v1/modes/:id/deactivate` | Modes |
| `PUT /api/v1/modes/:id/impacts/:zoneId` | Modes |
| `DELETE /api/v1/modes/:id/impacts/:zoneId` | Modes |
| `POST /api/v1/modes/:id/apply-to-zone/:zoneId` | Modes |
| `GET /api/v1/zones/:zoneId/mode-impacts` | Modes |
| `GET /api/v1/dashboard/widgets` | Dashboard |
| `POST /api/v1/dashboard/widgets` | Dashboard |
| `PATCH /api/v1/dashboard/widgets/:id` | Dashboard |
| `DELETE /api/v1/dashboard/widgets/:id` | Dashboard |
| `PUT /api/v1/dashboard/widgets/order` | Dashboard |
| `GET /api/v1/equipments` | Equipments |
| `POST /api/v1/equipments` | Equipments |
| `GET /api/v1/equipments/:id` | Equipments |
| `PUT /api/v1/equipments/:id` | Equipments |
| `DELETE /api/v1/equipments/:id` | Equipments |
| `POST /api/v1/equipments/:id/data-bindings` | Bindings |
| `PATCH /api/v1/equipments/:id/data-bindings/:bindingId` | What a reading measures (Sowel's spec 245) |
| `DELETE /api/v1/equipments/:id/data-bindings/:bindingId` | Bindings |
| `POST /api/v1/equipments/:id/order-bindings` | Bindings |
| `DELETE /api/v1/equipments/:id/order-bindings/:bindingId` | Bindings |
| `POST /api/v1/equipments/:id/orders/:alias` | Orders |
| `POST /api/v1/zones/:id/orders/:orderKey` | A zone's orders (deviation, D99) |
| `GET /api/v1/recipes` | Recipes |
| `GET /api/v1/recipes/:id` | Recipes |
| `GET /api/v1/recipe-instances` | Recipe instances |
| `POST /api/v1/recipe-instances` | Recipe instances |
| `PUT /api/v1/recipe-instances/:id` | Recipe instances |
| `DELETE /api/v1/recipe-instances/:id` | Recipe instances |
| `POST /api/v1/recipe-instances/:id/enable` | Recipe instances |
| `POST /api/v1/recipe-instances/:id/disable` | Recipe instances |
| `POST /api/v1/recipe-instances/:id/actions` | The `motion-light` script's actions |
| `GET /api/v1/recipe-instances/:id/log` | Recipe journal |
| `GET /api/v1/settings` | Settings |
| `PUT /api/v1/settings` | Settings |
| `GET /api/v1/settings/timezones` | The time zones the box knows (deviation, D41) |
| `GET /api/v1/system/timezone` | The home's time zone |
| `GET /api/v1/integrations/solite/permit-join` | Pairing window (deviation, D28; behind the token, D49) |
| `POST /api/v1/integrations/solite/permit-join` | Pairing window (deviation, D28; behind the token, D49) |
| `GET /api/v1/auth/status` | First start or login (Sowel's, D47); `homeLost: true`, not Sowel's, when the box had a home and its files are gone |
| `POST /api/v1/auth/setup` | The first account, confirmed at the box (Sowel's, D47, D48) |
| `POST /api/v1/auth/login` | Tokens (Sowel's, D47) |
| `POST /api/v1/auth/refresh` | New tokens (Sowel's, D47); the replaced refresh token gets them again for 60 s while they are unused (Sowel refuses it at once) |
| `POST /api/v1/auth/logout` | Closes the session (Sowel's, D47) |
| `POST /api/v1/system/factory-reset` | Erases the home and the account (deviation, D48) |
| `GET /api/v1/system/sowel` | Whether the box is attached to a Sowel, and which (deviation, D91) |
| `DELETE /api/v1/system/sowel` | Detaches: revokes Sowel's token (deviation, D91) |
| `POST /api/v1/system/sowel/pairing-code` | The admin asks for a pairing code (deviation, D91) |
| `POST /api/v1/system/sowel/pair` | Sowel posts the code and gets its token, no session needed (deviation, D91) |
| `GET /api/v1/history/:id` | The aliases of an equipment that have a place in the store (spec 116, D145) |
| `GET /api/v1/history/:id/:alias` | A series: 5-minute means for 7 days, hourly for 7 days, daily for 371 days (deviation, D145) |
| `GET /api/v1/history/sparkline/:id/:alias` | The 24 h sparkline, the last 48 half hours (spec 116, D145) |
| `GET /api/v1/health` | Liveness, public; with a token the integration, the device counts and the version (Sowel's route, same two answers, D92) |
| `GET /api/v1/backup` | The full backup archive (Sowel's path, Solite's file, D56, D89) |
| `POST /api/v1/backup` | Restores the full backup archive (Sowel's path, Solite's file, D56, D89) |
| `GET /api/v1/system/version` | The running version and the last check's latest release (Sowel's `VersionInfo`, a subset, D53, D65) |
| `POST /api/v1/system/version/check` | Checks for a release now (Sowel's route, D65) |
| `POST /api/v1/system/update` | Installs the signed update file in its body, or, with no body, pulls the latest release (Sowel's route takes no body, D53, D65) |
| `POST /api/v1/system/restart` | Restarts the box (Sowel's route, Solite's answer, D79) |
| `GET /api/v1/system/supervisor` | The supervisor's status: mode, boot cause, last incident, restarts (deviation, D58) |
| `GET /api/v1/system/resources` | The memories, the storage and the script recipes' rows (deviation, D78; `internal.total` and `runtime.recipes`, D95; `network`, the active link, spec 109; `saveFailure` and `setAside`, the home's files) |
| `GET /api/v1/system/health` | The box's health over time: 48 half hours and the last 30 days, with the colour limits and the verdict (deviation, D140) |
| `GET /api/v1/system/wifi` | The setup hotspot's status (deviation, D127; `portal::ROUTES`, served only through the hotspot, 404 elsewhere) |
| `GET /api/v1/system/wifi/networks` | The networks the box hears (deviation, D127; same reach) |
| `POST /api/v1/system/wifi` | The network a phone chose, to join (deviation, D127; same reach) |
| `GET /api/v1/plugins` | The installed script recipes, Sowel's `PluginInfo` (D89) |
| `GET /api/v1/plugins/store` | The catalogue's script recipes not installed, Sowel's store entries (D89) |
| `POST /api/v1/plugins/store/refresh` | Reads the catalogue again, answers `{count, source}` (D89) |
| `POST /api/v1/plugins/install` | Installs a script recipe from the catalogue (`{repo}`) or from a signed file (D89) |
| `POST /api/v1/plugins/:id/update` | Updates an installed script recipe to the catalogue's newer version (D89) |
| `POST /api/v1/plugins/:id/uninstall` | Removes an installed script recipe (D89) |
| `GET /api/v1/users` | The accounts, the first one first (Sowel's route, administrator only, D105) |
| `POST /api/v1/users` | Makes an account (Sowel's route, up to 8 accounts, D105) |
| `PUT /api/v1/users/:id` | Changes a display name, a role, `enabled` (Sowel's route, the first account fixed, D105) |
| `DELETE /api/v1/users/:id` | Deletes an account and ends its sessions (Sowel's route, D105) |
| `GET /api/v1/me` | The session's own `User` (Sowel's route, D105) |
| `PUT /api/v1/me` | The own display name (Sowel's route, D105) |
| `PUT /api/v1/me/preferences` | The own language (Sowel's route, `language` kept, `theme` accepted and ignored, D105, D106) |
| `PUT /api/v1/me/password` | The own password, new session answered (Sowel's route, D105) |

## Equipment types with behaviour

The types with Sowel's binding rules: each has a contract in the core's table
(`equipments::contracts`), which the interface loads as `ui/src/lib/equipment-contracts.json` (spec
127); `crates/core/tests/fixtures/binding-plans.json` holds the two plans together. The other ten are
accepted, stored and served, without rules. Recognition proposes the first eight; the other thirteen are picked by hand
(D112, D118, D120).

| Type | Why |
| ---- | --- |
| `light_onoff` | Relays and on/off lights (ZBMINIR2) |
| `light_dimmable` | Dimmers |
| `light_color` | Colour bulbs, the most common Zigbee lights (Philips, IKEA, Innr, Ledvance) |
| `shutter` | Roller shutters |
| `switch` | Plugs |
| `sensor` | Temperature, motion, contact, leak, smoke sensors |
| `button` | Remotes |
| `thermostat` | Thermostats |
| `water_heater` | A water heater on a relay: on/off, its power, its energy, its water temperature (aliased `water_temperature`, category `temperature_water`, out of the room's average); picked by hand (D112) |
| `heater` | An electric heater on a relay, eco when on and comfort when off; picked by hand (D112) |
| `water_valve` | A water or irrigation valve: on/off, the zone counts it (`waterValvesTotal`, `waterValvesOpen`); its irrigation keys are bound and aliased, nothing produces them yet; picked by hand (D112) |
| `energy_meter` | A plug or a clamp on a circuit: it binds `power` and `energy`, no order; its tile shows the live power and never an energy figure (spec 091); its page has the counters (spec 096) |
| `main_energy_meter` | The whole home's meter, same rules; one only: a second is refused 409 on create, not on update, as Sowel (spec 091) |
| `energy_production_meter` | Solar production, same rules; one only, as above; its figure in the success colour (spec 091) |
| `awning` | An awning on a shutter device: a position and the shutter's three orders; its tile says deployed and retracted (OPEN retracts, CLOSE extends); out of the shutter counts (spec 091) |
| `door` | A garage door or a motorised door: a position or a word and the shutter's orders; the zone counts it (`doorsTotal`, `doorsOpen`, from the word `OPEN`, `CLOSED`, `OPENING`, `CLOSING`, `FAULT`, else the position); its position is not a shutter's (spec 091) |
| `gate` | A gate on a relay and a contact: its trigger is bound as `command`, the contact as `contact_door`; its first data binding is the virtual `state` (spec 091) |
| `pool_pump` | A pool pump on a relay: on/off; out of the light counts (spec 091) |
| `pool_cover` | A pool cover on a shutter device: a position, the shutter's orders; its first data binding is the virtual `cover_state`; out of the shutter counts (spec 091) |
| `vmc` | A two-speed ventilation on one or two on/off relays bound as `low` (required) and `high` (optional): its speed is off, V1 or V2, set by the logical order `speed` (below); candidate-based, its two roles are told by the order of the relays' keys, not by a category, as Sowel; picked by hand (spec 094, D120) |
| `appliance` | A washing machine or a dryer on a plug: it binds `generic`, `power` and `energy`, no order; its tile shows its power and its state, on or off from the power; the job phase, progress and remaining time are not ported (spec 091) |

### Virtual data bindings

A gate and a pool cover have, first in `dataBindings`, a binding that no device holds (Sowel's
`buildGateStateBinding`, `buildCoverStateBinding`, `src/equipments/equipment-manager.ts`): it is
built on read, never stored, saved, historised or counted in the bound of 8 data bindings. Its JSON
is Sowel's: `id` `virtual:gate_state:<equipmentId>` or `virtual:cover_state:<equipmentId>`,
`deviceDataId`, `deviceId` and `deviceName` empty strings, `alias` `state` (gate) or `cover_state`,
`key` `gate_state` or `cover_state`, `category` `opening_state`, `type` `enum`, `value`, no `unit`, `lastUpdated`
and `lastChanged` the read's time, `stale` `false`. A data binding's `type` may be `enum` and its
`deviceId` and `deviceDataId` empty for this category only; the contract test checks it.

- **Gate** (`deriveGateState`): `open` when one `contact_door` binding is `false`, `closed` when all
  of them are `true`, else `unknown` (no contact, or a null or non-boolean value and none open; a
  contact whose device is `offline` counts as null, where Sowel reads its last value whatever the
  status, so that a dead sensor never says `closed`, and the event is also sent when its device goes
  offline or comes back;
  Sowel also reads LoRa `RS` keys and the values `0` and `1`, which no device of the box gives). After a successful order on the alias `command` the state is
  `unknown` until any data binding of the gate updates (Sowel's `trackGatePending`; the mark is kept
  in RAM, not saved). The engine sends `equipment.data.changed` with alias `state` after each
  update of a data binding of a gate (no `previous`) and when the press is marked (value `unknown`).
- **Pool cover** (`deriveCoverState`): from the `shutter_position` binding, `CLOSED` at 5 or less,
  `OPEN` at 95 or more, `PARTIAL` between, `null` with no numeric position (a boolean or an empty
  string is 0, so `CLOSED`, as Sowel's `Number(value)`).
- **Status**: the virtual binding counts as a binding for the status (as in Sowel's
  `deriveEquipmentStatus`): such an equipment is not `offline` for lack of data bindings, and it
  adds no device.

Deviations, named: the derived gate `state` events are sent after all the raw events of one
message (Sowel interleaves raw and derived, binding by binding; the last value is the same); a
recipe reads the stored bindings, so it does not see a gate's virtual `state` as Sowel's recipes do;
the gate's detail page button says open, close or operate by the gate's state where Sowel's full
view says "Command" (`controls.gate.command`).

### The `speed` order of a ventilation

`POST /api/v1/equipments/:id/orders/speed` on a `vmc` is Sowel's logical order (spec 153,
`executeVmcSpeed`): an alias that has no binding, resolved into the orders of the `low` and `high`
bindings. The values are Sowel's `normalizeVmcSpeed` (`off`, `v1`, `v2`, `false`/`true`, `0`/`1`/`2`,
`on`, `low`, `high`; anything else 400 `Invalid VMC speed: <value> (expected off, v1 or v2)`) and
its plan is `planSpeedTransition`: the relay to switch off before the relay to switch on, whatever the
state read (`v2` with no `high` relay 400 `This VMC has no high-speed relay: V2 is unavailable`). The
steps go one after the other, each when the previous was acknowledged, and the first failure ends the
order (502 with its reason). The events are Sowel's: each relay step `equipment.order.executed` with
`partOf` `speed`; at the end a summary `equipment.order.executed` on `speed` with `composite: true`
and `equipment.data.changed` on `speed` (no `previous`); a failed step is its own
`equipment.order.failed` (no `partOf`), the steps already done then summed up with `composite`, and
nothing on `speed`. An order on `low` or `high` themselves is an ordinary one.

Deviations, named (D120): **every binding of a role must succeed before the sequence goes on**
(Sowel: at least one device of the role dispatched; a role bound to two devices could switch
`low` on while one `high` relay failed to switch off); `speed` is resolved whole before anything
is sent (a missing `low` or `high` binding is 404 with nothing sent; Sowel finds it at the step,
after the break step left); no `computedData` on the equipment (the interface reads the live
`low` and `high` states and the `speed` event); no warning log when both relays read on; the events
of a step are sent when its last command is answered; no `ventilation` zone tile family and no
energy default.

Not ported for these types, and named: the LoRa `RS*` reed-switch rule of the gate,
`inferBindingCategory` (the per-binding category override), the multi-action gate (an enum order with
`OPEN`, `CLOSE` and `STOP` buttons), the gate's confirmation and `invertDirection`, the appliance's
job phase and derived run state, the pool pump's runtime, `powerTotal`, the electrical staleness
windows of the metering types; the `awnings` zone tile (Sowel's route refuses the family).

Energy counters (spec 096, D121): a tracked meter's equipment has Sowel's `computedData`
(`ComputedDataEntry`: `alias`, `value`, `unit`, `category`, `lastUpdated`) with `energy_hour`,
`energy_day`, `energy_month` and `energy_year` in Wh, and `equipment.data.changed` events with
`previous: null` for them. Differences of value: 5 meters at most; only an equipment with an
`energy` binding on a device that has a counter (`energy_total`) is enrolled (Sowel also enrols a
power-only submeter, and an `energy_meter` with no binding, at 0); the credit is the difference of
the device's counter, not a sum of stored points (the same figure in steady running, and right
after a gap); the events are sent at most once a minute per meter (Sowel: 5 s after each `energy`
event) and at each hour; `lastUpdated` is `null` before the clock is set.

Not ported from Sowel's heater contract (`src/shared/heater-contract.ts`, spec 217), D112: the
pilot-wire wiring (`pilot_wire_mode` data, `set_pilot_wire_mode` order category,
`HEATER_CATEGORY_ALIASES`), as no device of Solite produces them yet.

## Left out

Sowel's equipment types and equipment fields that Solite does not have, on purpose. A create or an
update with such a type answers `400 {"error": "Invalid equipment type: <type>"}`, a list filtered
by it is empty; such a field is ignored in a body and never served.

| Kind | Name | Reason |
| ---- | ---- | ------ |
| union EquipmentType | `home_battery` | Sowel's read-only home battery (its spec 258): no device of the box reports one |
| union EquipmentType | `washing_machine` | A connected machine that reports its cycle (Sowel's spec 246): no Zigbee device of the box does; a machine on a plug is `appliance` |
| union EquipmentType | `window` | A motorised window (Sowel's spec 257): not ported; it takes a shutter device's orders |
| field | `Equipment.annexId` | Set by a Sowel on what one of its annexes brought (Sowel's spec 230), read-only there: the box is the annex |
| field | `Equipment.cameraNotify` | The camera detections that notify (Sowel's spec 251): the box has no camera and no notification |

`DataBindingWithValue.ofMeter` (Sowel's spec 266) is not served either: it marks the on/off of a device
set to "Measures only" (its spec 263), a setting the box does not have.

What Sowel has for running a home battery (its specs 273 and 275) comes with `home_battery` and is left
out with it: the data categories `battery_setpoint` and `battery_cell_voltage`, the order category
`set_battery_power`, the event `energy.battery_control.changed` and the route `GET
/api/v1/energy/battery-control`. So is `GET /api/v1/energy/installation` (its spec 274: the
subscribed power and the solar peak a display scales itself on), settings the box does not have.

## Former names

Names Solite has that Sowel renamed, until Solite follows. The new name gives the meaning the
catalog is held to. There is none.

| Kind | Name | Sowel's name | Issue |
| ---- | ---- | ------------ | ----- |

A gate's state was sent as `gate_state` and a pool cover's as `cover_state` before spec 128: the interface
still reads the first. Neither reached a Sowel, whose mirror of a box skips a binding without a device and
derives its own. The other names Sowel's spec 271 merged (`pool_water_temperature`,
`home_battery_level`, `cycle_energy`, `display_wake`...) are given by no device of the box and written in no
file.

## Contract differences

What a type binds here (`equipments::contracts`) and not in Sowel's `EQUIPMENT_CONTRACTS`, or the
reverse, role by role: the contract test compares the categories each role reads and accepts, and every
row must differ for each of its types and roles.

| Types | Roles | Why |
| ----- | ----- | --- |
| `light_onoff`, `light_dimmable`, `light_color`, `switch`, `thermostat`, `heater`, `water_heater`, `water_valve`, `pool_pump`, `vmc`, `energy_meter`, `appliance` | `voltage`, `current` | By hand here: each takes one of the 32 series of the history (D145, D161). The main and the production meters have them |
| `switch`, `water_heater` | `solar`, `solar_state` | The second relay that the solar surplus drives, bound by hand in Sowel: the box has no such recipe |
| `sensor` | `sensitivity` | No device of the box gives this setting |
| `heater` | `pilot_wire_mode` | The pilot wire is not ported (D112) |
| `water_valve` | `flow` | No device of the box gives this category |
| `gate` | `state` | Virtual, derived on read (see "Virtual data bindings") |
| `pool_cover` | `cover_state` | As above |
| `vmc` | `speed` | A logical order here (see "The `speed` order of a ventilation"), a computed reading in Sowel |
| `pool_pump` | `runtime_daily` | Computed by Sowel from its history: not ported |
| `door` | `state` | Its word is also read from a `generic` reading, Sowel's name of before |
| `appliance` | `state`, `on`, `phase`, `progress`, `remaining_time`, `cycle_energy`, `cycle_water`, `door` | A connected machine's cycle: no Zigbee device of the box reports one, an appliance is a machine on a plug |
| `sensor` | `temperature`, `humidity` | Sowel's role also reads the other measures (`temperature_water`, `temperature_soil`, `temperature_other`, `humidity_soil`, `humidity_other`): no device of the box declares them. They are a binding's category, worked out on each read (`equipments::measure`) |
| `water_heater` | `water_temperature` | As above for `temperature_water`: the device declares `temperature`, and the water heater's binding reads it as its water's |
| `gate` | `contact` | Sowel's role also reads `contact_window`: no device of the box declares it |
| `pool_cover` | `position`, `state` | Sowel's role also accepts `pool_cover_position` and `pool_cover_move`: no device of the box declares them, a cover's relay gives the shutter's orders |

## Meaning deviations

Units of the catalog that are not those of Sowel's category table (`none`: no unit).

| Category | Key | Unit | Why |
| -------- | --- | ---- | --- |
| `voltage` | `voltage` | `mV` | A battery's voltage, stored and served in mV; the mains' is in V, the table's unit. Sowel's table tolerates it (battery devices declare their cell in mV) |
| `light_brightness` | `brightness` | `none` | The raw level, 0 to 254, on the order's `min` and `max` scale, which is the table's meaning; a `%` would change what is displayed |

## Deviations

Names Solite has and Sowel does not, each kept by a decision. Differences of value (bounds,
error texts, fields refused) are listed in the decisions themselves (D13, D14, D16 to D18, D41 to
D44, D47 to D49, D53, D56, D58, D65 to D67, D78 to D80, D89 to D91, D95, D99, D104, D119, D125, D127, D129).

| Kind | Name | Decision |
| ---- | ---- | -------- |
| route | `GET /api/v1/settings/timezones` | D41 |
| route | `GET /api/v1/devices/:/equipment-proposal` | D90 |
| route | `GET /api/v1/zones/:/recipe-proposals` | D90 |
| route | `GET /api/v1/integrations/solite/permit-join` | D28 |
| route | `POST /api/v1/integrations/solite/permit-join` | D28 |
| route | `POST /api/v1/system/factory-reset` | D48 |
| event | `system.sowel.changed` | D91 |
| event | `device.updated` | D129 |
| route | `GET /api/v1/system/sowel` | D91 |
| route | `DELETE /api/v1/system/sowel` | D91 |
| route | `POST /api/v1/system/sowel/pairing-code` | D91 |
| route | `POST /api/v1/system/sowel/pair` | D91 |
| route | `GET /api/v1/system/supervisor` | D58 |
| route | `GET /api/v1/system/resources` | D78 |
| route | `GET /api/v1/system/health` | D140 |
| route | `GET /api/v1/system/wifi` | D127 |
| route | `GET /api/v1/system/wifi/networks` | D127 |
| route | `POST /api/v1/system/wifi` | D127 |
| setting | `update.manifestUrl` | D67 |
| setting | `update.autoCheck` | D133 |
| setting | `recipes.catalogue` | D78 |

Differences of value in the multi-output relays (D119), no new name: a relay's outputs are
`state_l<n>` from the endpoint number (1 to 8), as Sowel's Zigbee2MQTT plugin names a MINI DUO's;
model-specific names (`left`, `right`, Tuya's remapped channels) are not produced; at most 4
outputs; the equipment form's picker does not hide a channel already bound (Sowel's
`freeCandidates`), ticks the first channel of a device with several until another is picked
(Sowel ticks none), and its solar-panel labels are not ported. A `heater` and a `water_valve` bind
one output of such a relay, with the same picker, where Sowel's heater takes every point of the
device and its valve is key-driven (D148); a `water_heater` binds one output and its data alone,
as Sowel's (D155).

Differences of behaviour in the orders that fail (Sowel's `order-confirmation-tracker.ts` and
`order-repeat.ts`), none a new name: an order counts as failed when the device does not acknowledge it
(Sowel: when the bound reading does not take the ordered value within 30 s), with
`equipment.order.failed` and a line in the recipe's log, no `equipment.order.unconfirmed`,
`equipment.order.outcome` nor alarm; it is never sent again (Sowel sends it once more when the device
goes from offline to online within the hour, but for the equipments of a linked box): a lamp put back on
at its wall switch comes back exactly as after a power cut, and would be switched off at the person who
has just turned it on.

Differences of value in the authentication (D47 to D49, D105), none a new name: up to 8 accounts
(see **Users**; no API token, no MFA: `trustedDeviceToken` is accepted and ignored); `preferences`
has `language` only; opaque tokens (32 hex characters), not
JWTs, and logout closes the access token too; passwords of 8 characters or more (Sowel: 6); setup
answers 403 `{"error", "confirmRequired": true}` until a person at the box confirmed (D48); one
rate limit for the box (10 attempts per minute on setup and login together); `/ws` reads the token
from the first `bearer.` subprotocol other than `bearer.none`, and the box echoes `bearer.none`
only, so a client that offers `bearer.<token>` alone gets no subprotocol echoed there (D49).

Differences of value in the updates (D53, D65), none a new name: `POST /api/v1/system/update` takes
the signed update file as its body (`application/octet-stream`) **or** an empty body, which pulls
the latest release; Sowel's route takes no body. It answers Sowel's `{success, message}`, its
`{error}` shape, its 409 `Update already in progress` and its 400 `No update available`, when the
update is installed (Sowel answers at once and reports its progress by events; Solite sends the
same events, D92, and answers when the installation ends). `POST /api/v1/system/version/check` answers Sowel's `VersionInfo`, its 429 (60 s between
two checks, Sowel 10 s, no `Retry-After` header) and its 500 `Update check failed: ...`;
`GET /api/v1/system/version` answers `current`, `latest`, `updateAvailable` and `releaseUrl` from
the last check (`null` and `false` before one), without Sowel's two Docker fields
(`dockerAvailable`, `composeManaged`); `updateAvailable` is false when the release's `minVersion` is
above the running version (Sowel has no such rule). The settings `update.manifestUrl` and
`update.autoCheck` are Solite's own (D67, D133).

Differences of value in the history (D145, replacing D94), no new name: what is recorded is Sowel's default rule (`src/shared/history-defaults.ts`: `CATEGORY_DEFAULTS_ON`, `ALIAS_DEFAULTS_ON`, `ALIAS_DEFAULTS_OFF`, the forecast `j<n>_` aliases; no per-binding `historize` choice), numeric data only, less the cumulative `energy` and `energy_total` (the energy meters'), at most 32 series; `aggregation=raw` answers the 5-minute means of the last 7 days (`resolution` says `raw`; Sowel's raw is every reading) and a `raw` range over 48 hours is answered as `1h` (the body says so); the `min` and `max` of an hour or a day are those of the 5-minute means, days are UTC and kept 371; an answer holds at most 600 points; `aggregation=auto` is Sowel's `autoResolution` (`src/history/history-query.ts`) exactly, the range in hours not rounded, with the box's bounds only: a `power` range over 24 hours is `1h` as in Sowel, but the box holds hours for 7 days, so the answer of a `power` `auto` over 30 days is the last 7 days of hours, where Sowel's has all 30; and a `raw` range over 48 hours is `1h`; Sowel's `status`, `retention`, `bindings`, the `PUT` flag and the zone sparkline are not served.

Difference of value in the health (D92), no new name: another method than `GET` on `/api/v1/health` answers 405, as every route of the box (Sowel's server answers 404); a request with a token is refused the extra fields while no account exists.

Differences of value in a recipe instance's write (D124, spec 099), none a new name or shape: `POST`, `PUT`, `DELETE /api/v1/recipe-instances` and `POST .../enable` and `.../disable` answer `503 {"error": "Recipes busy"}` when the box's recipes have not taken the write within 5 seconds (nothing was done), which Sowel's routes never answer; and the settle after the deletion of an equipment or a zone (an instance's settings pruned, an instance disabled) is applied a few milliseconds after the answer, where Sowel's runs in the request; the recipe actions of a mode (toggle, params) run a few milliseconds after the activation, and `POST /api/v1/modes/:id/apply-to-zone/:zoneId` answers `503 {"error": "Recipes busy"}` when 8 other pairs wait for the recipes' task, and any request body nested over 16 levels of arrays and objects answers `400 {"error": "JSON nested too deeply"}` before it is parsed, which Sowel's routes never answer (its real bodies stay under 8 levels).

A field of Solite's own in the health (D129): with a live token the answer adds `"mode"`, `"normal"` or `"safe"` (both safe modes), which Sowel's health does not have: the Sowel the box is attached to tells the box's safe mode from it. Sent only where `version` is, never to a stranger.

Differences of value in the restart (D79), none a new name or shape: `POST /api/v1/system/restart` is Sowel's
route (it restarts Sowel's container through docker, answers `{success, message}` and refuses with 400, 403, 409 and 503
of its own); Solite's restarts the box, answers the same shape, 200 `{"success": true, "message": "Restarting"}`, and refuses with 409 while an update, an
update check, a backup, a recipe install or a catalogue refresh (`Recipe install already in
progress`, `Recipe catalogue refresh already in progress`) or a probation is on (401 without a
session, as every route).

Differences of value in the safe mode (D58), none a new name: while the supervisor holds the engine
stopped, every request that is not a `GET` answers 503 `{"error": "Safe mode: the engine is
stopped"}`, except the account's routes (`/auth/*`), `POST /api/v1/system/update` and `POST
/api/v1/system/version/check`, `POST /api/v1/system/restart` (D79) and `POST
/api/v1/plugins/:id/uninstall` (D78, D89, the way out of a script that breaks the engine). Sowel has no
such mode. In that mode the radio is stopped and every device heard once reads `"status": "offline"`
(its equipments with it), whatever its last message: the Sowel the box is attached to must not take
values that no longer move for live ones. When the box serves no home of its own (the bare safe mode,
or a home that cannot be read), every route behind the gate answers 503 `{"error": "Safe mode: the
home is not loaded"}` and `/ws` closes with 1013, where Sowel's server would say 401 and 4001: Sowel's
annex client reads these two as a link revoked for good.

## Users

Spec 077 (Sowel's `src/shared/types.ts` `User`, `UserRole`, `UserPreferences`;
`src/auth/auth-middleware.ts`'s `STANDARD_WRITE_ALLOWLIST`, `isMutationDeniedForStandard`,
`requireAdmin`; `src/api/routes/users.ts` and `me.ts`; `src/auth/auth-service.ts`). Served as
Sowel's: the eight routes of the Routes table with its JSON and its texts (`Username already
exists`, `User not found`, `Cannot remove the last admin`, `Cannot delete your own account`,
`Current password is incorrect`, `Admin access required`), unknown body fields ignored, the two
roles, a `standard` session passing only Sowel's allow-list cut to the routes the box serves (an
order, a zone order, a mode on, off or applied to a zone, a recipe action, `PUT /me`,
`/me/preferences`, `/me/password`, the logout), the admin-only reads (`/users`, `/backup`, `GET
/settings`), the revocation (a role or `enabled` that changes, a deletion and a password change end
the account's sessions), Sowel's token passing the same allow-list plus its own
`DELETE /system/sowel` (D125). Differences of value (D105): at
most 8 accounts (409 `Too many users`, also when the file would pass its cap) and a `users.json` of
at most 4 KiB, read when a request needs it, never held in RAM, and in the archive of `/backup` (encrypted, with `auth.json`, restored with `?accounts=true`, spec 108);
the first account (`auth.json`) is always an enabled administrator (400 `Cannot change the first
account` for a role or `enabled` that really changes, and for its deletion); a disabled account
answers 403 `Account disabled` after the password was checked (Sowel's answers before, which tells
a stranger the name exists); passwords of 8 to 128 characters (Sowel: 6); user names and display
names of 1 to 64 characters without a control character; `preferences` limited to `language`
(`fr` or `en`; `theme`, which Sowel's interface sends, is accepted and not kept, the interface keeps it in the browser, D106); `PUT /users/:id` answers 500 `Users file unreadable`, as every write of `/users`,
for a file that cannot be understood (nothing is overwritten); 8 sessions in all, shared by every
account; `GET /system/resources`, `GET /system/supervisor`, `GET /system/health` and the `GET` of the pairing window are
administrator-only (Sowel has no such routes) while `GET /system/sowel` stays open to every role;
`PUT /me`, `/me/preferences` and `/me/password` are open to every account. Left out: an administrator's password reset (Sowel has none),
the notification
preferences, two-factor authentication, API tokens and shared access.

## Modes

Spec 061 (Sowel's `src/shared/types.ts` `Mode`, `ModeWithDetails`, the `mode.*` events;
`src/api/routes/modes.ts`; `src/modes/mode-manager.ts`; `docs/technical/data-model/modes.md`; Sowel's
spec 219, groups). Served as Sowel's, groups and `activatedAt` included: modes of one group exclude
each other (activating one sends a `mode.deactivated` for each other active mode of its group; a
mode moved into a group keeps the most recently activated).

Spec 071 adds the impacts (`ZoneModeImpact`, `ZoneModeImpactAction`; `PUT` and `DELETE
/modes/:id/impacts/:zoneId`, `GET /zones/:zoneId/mode-impacts`, `POST
/modes/:id/apply-to-zone/:zoneId`; `src/modes/mode-manager.ts`'s `setZoneImpact`, `executeImpact`,
`applyModeToZone`): turning a mode on switches its group's others off, runs its impacts, then sends
`mode.activated` (`{modeId, modeName}`, the impact count only in the log); turning it off, or on
when it already is, runs nothing. Differences of value (D98): at most 32 impacts, 8 actions each,
a value or params of at most 256 bytes of JSON, a file of at most 8 KiB (400 for the actions, 409
`Mode impacts are full` for the rest), a `PUT` on an existing pair keeps its `id` (Sowel's
`setZoneImpact` answers a new one), and the impacts are read from `mode-impacts.json` when a
request needs them, never held in RAM.

Left out, each a 404 on the box: the triggers (`GET /modes/:id/triggers`) and the whole calendar (`/calendar/*`, `calendar.*`). Sowel's
admin / standard split (issue #912) is served (see **Users**): a `standard` session turns a mode on
and off and applies it to a zone, an administrator edits it. Differences of
value: at most 8 modes (400 `Too many modes (8)`), a name of 1 to 64 characters after trimming
(`Invalid name`; Sowel: non-empty), unknown body fields refused (400 `Unknown field: f`), no audit
row. `modes.json` and `mode-impacts.json` are in the archive of `/backup`. The script API's `mode()` stays
`Not available in Solite`: Sowel's draft defines it as the active mode *of the zone*, and Sowel's
modes belong to no zone.

## Dashboard

Spec 075 (Sowel's `src/shared/types.ts` `DashboardWidget`, `WidgetConfig`, `WidgetFamily`;
`src/api/routes/dashboard.ts`). Served as Sowel's, the five routes with its JSON (an absent field
omitted, an empty label or icon omitted, `config: {}` answered `{}`), its texts (`Equipment not
found`, `Zone not found`, `Recipe instance not found`, `Recipe declares no tile`, `Widget not
found`) and its leniency (unknown body fields ignored, `PATCH` with no body answers the widget).
Differences of value (D104): at most 16 widgets and a file of at most 4 KiB (409 `Dashboard is
full`, 400 past a text bound: a label of 64 characters, an icon of 32, 8 shown values of 32
characters), a body of at most 4 KiB (413), an equipment of a type without behaviour refused (400
`Equipment type not supported on the dashboard`; Sowel pins any type but `display`), a recipe
widget refused after its lookups (no recipe of the box declares a tile) and so never stored, the
family subset of four (`lights`, `shutters`, `heating`, `sensors`: Sowel's route accepts the
same), no `timed` tile (the key is kept as given), `PUT /widgets/order` with at most 16 ids. The
widgets are read from `dashboard-widgets.json` when a request needs them, never held in RAM, and
the file is in the archive of `/backup`; deleting an equipment or a zone drops its widgets (Sowel's
`ON DELETE CASCADE`).

The offline tile is Sowel's (`OfflineTile.tsx`) without the solar panel's and the annex's cases. A refused order is said in one line
at the bottom of the screen (Sowel writes an outcome line on the tile). A screen refused for want of
a seat says "Too many screens" (the box's own bound, four screens).

## Script recipes

Script recipes (spec 041, D73 to D76) follow Sowel's script-recipe draft (`roadmap/ai-script-recipes/spec.md`
in Sowel's repository: "The idea", "Script API (first cut)", "Rules enforced by the host"), which has no
code in Sowel yet. They add no route, field or event: a script recipe is served through Sowel's
recipe routes, with Sowel's `RecipeInfo`, `RecipeSlotDef`, `RecipeInstance` and `RecipeLogEntry`.
What differs from the draft is the script API's own (this section is prose, not a table the contract
test reads), each kept by D75 or D74:

- **Added to the draft**: the script's `id` (1 to 64 characters among `a-z`, `0-9`, `-`, 1 to 32
  when installed; never `store` or `install`, reserved since spec 042 when the store routes sat
  under `/recipes`; the draft has none) and an optional `version` (shown in the start line only;
  `x.y.z` and the signed header's when installed, spec 042); `onMotionReport(fn)`, called
  with the value, the equipment's id and whether the sensor said motion before (`null` when it
  had no value; what Sowel's `previous` says, D159) on every motion report of a motion sensor of the zone, so that a safety
  auto-off can be reset by fresh motion; `cancel(id)` for the timers;
  `console.log` as `log`; `validate(params, home)` with a second argument, `home.equipment(id)` giving
  the `name`, `type`, `zoneId` (Sowel's `Equipment` fields), `orders` and `data` of an equipment
  named in the params, and `home.zone(id)` giving `{ id }` for a zone named in the params that
  exists, else `null` (the draft's `validate` has
  `params` only, and no way to check bindings). A Sowel issue proposes `id`, the zone slot rule,
  `onMotionReport` and `validate(params, home)` for the draft.
- **Added** (spec 054): `now().localTime`, the home's time of day as `HH:MM` in its time zone,
  where a Sowel recipe reads the server's `new Date()`; and a slot's `group`, kept in the info.
- **Left out**: `mode()` (the draft gives the active mode *of the zone*, and Sowel's modes belong to no zone), the tariff period in `now()`, `energy.claim/release`, history
  reads, the observation mode, a per-instance order rate limit, `state.alarm` semantics; a script
  that calls `mode`, `energy` or `history` gets `Not available in Solite: <name>`.
- **Added** (spec 055): `now().localWeekday`, the home's weekday (0 = Sunday, `null` while the clock is not set), as `localTime`; a slot of type `data-key` (a text of at most 64 bytes naming a data of the equipment of the first single `equipment` slot; the form offers its aliases) and one of type `text` (a text of at most 64 bytes, checked by the recipe's own
  `validate`, where Sowel checks nothing) and a slot's `hiddenWhen` (`{slot, equals}`, kept in the
  info; only the interface uses it).
- **Functions have no source**: QuickJS is built without keeping the source text of functions
  (`JS_NO_FUNCTION_SOURCE`, D74): `Function.prototype.toString` of a script's function answers
  `function f() { [native code] }`, where Sowel's engine gives the source.
- **Synchronous host calls**: `get`, `order` and the others answer at once (a superset of the draft,
  where they resolve through promises); a promise's `then` still runs after the call.
- **One context per recipe**: the instances of a script recipe share one QuickJS context, in the engine's one runtime
  (the draft: one per instance), so a script's top-level variables are shared and what belongs to
  one instance lives inside `start`.
- **An overrun fails the recipe**: a call over its time, memory or stack stops every instance of the
  recipe, which comes back after a minute (the draft stops the instance with `state.alarm`).
- **Validation is the host's**: the texts are Solite's own, `Invalid params: <text>` (Sowel has no
  generic slot validation: each of its recipes checks itself), then the script's `validate`.
- **`onZone(alias, fn)`** is called on every `zone.data.changed` of the instance's zone with the
  aggregate's current value, for `motion`, `luminosity` and `motionSensors`; **`get` and `order`**
  take a slot name only (never an id; `order`'s fourth argument, Solite's own, narrows the slot to
  some of its ids), read the data of category `on_off_state` first for the alias
  `state`, and send through a `toggle_power` binding first, as Sowel's helpers do;
  the `state` and `brightness` of a light on several modules cover them all, as Sowel's (D154), and
  an unknown light reads `null`, where Sowel's `isAnyLightOn` says off.

- **What a restart keeps**: as in Sowel, a script reads `state` back after a restart. Unlike
  Sowel, which keeps every state while an instance is stopped, Solite keeps it across a stop only
  when its `status` is `running` and the stop is a change of the settings, an update or a failure
  of the script, never a disable. `schedule-on-off` 2.0.4 then switches off a window whose end was
  missed, where Sowel's 2.0.3 writes `idle` at each start (and at a stop) and sends nothing.
- **Without a clock**: an instance with times of day says so in its log, and `GET /api/v1/health`
  gives `"clockSet": false` to a signed-in caller (Solite's own; a Sowel server always has a clock).

## Installed script recipes

Script recipes installed from a catalogue or a signed file (spec 042, D78) are served at Sowel's
`/plugins` routes (spec 059, D89): a recipe is a package of `type: "recipe"`, as in Sowel's plugin
store. Differences of value, none a new name:

- `GET /api/v1/plugins` lists the script recipes the box runs (the built-in scripts of
  `--recipe-script` too) as `PluginInfo`: `enabled` is always `true`, `status` `connected`,
  `deviceCount` and `offlineDeviceCount` 0, `source` `registry`; `installedAt` is the install's
  time while the box runs, and `null` when the clock was not set at the install or the box
  restarted since (Sowel: always a date). A recipe refused at start is not listed (its reason is in
  `GET /system/resources`).
- `GET /api/v1/plugins/store` is Sowel's bare list without the installed ones; `isOfficial` is
  always `true` and `tier` `official` (the one catalogue is the author's); `compatReason` reads
  `Requires Solite >= x`, where Sowel's reads `Requires Sowel >= x`. The catalogue's `repo`
  (`owner/name`), `category`, `author` and `tags` are optional: an entry without a `repo` gets
  `solite-recipes/<id>`. A `category` that is not one of Sowel's (`lighting`, `climate`, `water`,
  `schedule`, `safety`, `energy`) is dropped, and `GET /api/v1/plugins` gives an installed recipe
  without one the category `other`, as Sowel does.
- `POST /api/v1/plugins/store/refresh` answers `{count, source}`, `source` `remote` (a read) or
  `local` (a failed read keeps the held list, the reason is in the log and in `GET
  /system/resources`), and at most once a minute (429, Sowel 10 s).
- `POST /api/v1/plugins/install` takes `{repo}` (`confirmed` and `expectedSha256` are accepted and
  ignored: the signature is the check) **or** a signed file as the body
  (`application/octet-stream`; Sowel's takes no file, as for `/system/update`, D53), and answers
  `{"success": true}`; 404 `Plugin not found`, 400 `Invalid 'repo' field (expected owner/repo)`, 409
  `Recipe already installed`.
- `POST /api/v1/plugins/:id/update` and `/uninstall` answer `{"success": true}`; their statuses
  are Solite's (404 unknown, 409 while another job runs or when nothing is newer, Sowel 500). An
  uninstall removes the recipe's file and keeps its instances, as Sowel's.
- `GET` and `POST /api/v1/backup` are Sowel's paths with Solite's file (D56): a password-protected
  archive in `X-Backup-Password`, not Sowel's ZIP; `POST` takes the Solite-only query flags
  `?wifi=true` (the Wi-Fi settings and the network link setting) and `?accounts=true` (the accounts,
  spec 108) and answers `files`, `wifi` and `accounts` besides `success` and `message`. Sowel's
  `/backup/local` and `/backup/restore-local` are not served.

The setting `recipes.catalogue` is Solite's, as `update.manifestUrl` (D67). The file format
(`SOLITERS`, a header of 128 bytes signed with the recipe key) and the catalogue's (`recipes.json`)
are Solite's; a Sowel issue proposes them as a common format.

Proposals (spec 063, D90): `GET /api/v1/devices/:id/equipment-proposal` and `GET
/api/v1/zones/:id/recipe-proposals` are Solite's own, read-only; the catalogue's optional `needs`
(what a room must hold for an entry to be proposed) is Solite's own field of `recipes.json`.
