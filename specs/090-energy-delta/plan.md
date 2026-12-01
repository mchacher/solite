# Plan: Spec 090

Increment 086a of [spec 086](../086-energy/plan.md); its test plan (lines 9-40 of 086's plan) is
copied below and completed with what the checks against the code added.

## Steps

- [x] 1. Living spec updated (README, subset doc); roadmap row; D117 named
- [x] 2. Radio: counter kind `energy_total`, `mains_voltage`, `power_factor`, the 6-attribute scale read, the reporting records
- [x] 3. Catalog and registry: data specs, the delta, the conversion, the lazy add, one `voltage` per device
- [x] 4. Simulated plug: voltage, power factor, the 6-attribute scale, `scenarios/plug.json` and `plug-restart.json`
- [x] 5. Tests (moved and new), contract names test
- [x] 6. Demo on the Mac (`--sim scenarios/plug.json`)
- [x] 7. D117, memory-budget unchanged (checked), roadmap

## Test plan

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| measures | A counter of 1.000, 1.004, 1.010 kWh (divisor 1000) | Measures `energy_total` 1, 1.004, 1.01 kWh, 3 decimals, not rounded to 10 Wh |
| measures | Counter with divisor 100 and with divisor 1000; scale not known | Exact in both; dropped and scale asked when unknown |
| measures | RMSVoltage 2304 with divisor 10 | `mains_voltage` 230.4 V |
| measures | RMSVoltage `0xFFFF`; 5000 with divisor 10 (500.0 V); 5001 (500.1 V) | No measure; valid `mains_voltage` 500; no measure |
| measures | PowerFactor 98, −100; `0x80`; 101 | `power_factor` 0.98, −1; no measure; no measure |
| measures | The battery's `voltage` (Power Configuration 0x0020) | Unchanged: `voltage` V with `device_value` in mV |
| measures | The scale attributes of Electrical Measurement | Six: power, current and voltage, multiplier and divisor, in one read |
| reporting | The records sent at pairing for 0x0B04 and 0x0702 | The five rows of R4's table (and the demand's 60 s) |
| registry | Counter 1.000, 1.004, 1.010 | `energy` 0, 4, 6 Wh; `energy_total` as received |
| registry | The first report ever | `energy` 0, baseline set |
| registry | A counter that goes back | 0 Wh, a warning, baseline set again; the next report credits from it |
| registry | A jump of 10.001 kWh, and one of 10.000 kWh | 0 Wh with a warning; credited |
| registry | The same counter twice | The second gives 0; `lastUpdated` moves |
| registry | Both data go to the `updated` callback | `energy_total` first, then `energy` |
| persist | A restart between two reports (devices and readings saved and loaded) | The Wh between them credited once, at the first report after the start |
| persist | A stored `energy` of 12.34 kWh (same id), a counter report of 12.35 | `energy` in Wh with the same id, 10 Wh; `energy_total` 12.35; definitions marked changed once |
| persist | At the conversion, a counter 5 Wh below the stored kWh value; one 15 Wh below | 0 Wh without a warning; 0 Wh with a warning |
| persist | A device at 8 data with a stored kWh `energy` | `energy` converted in place into `energy_total` (same id), no Wh `energy`, one warning |
| persist | The crash edge: converted `devices.json`, old `device-values.json` (kWh `energy` value) | Loads; `energy` shows the old figure; the next report gives a delta, or 0 Wh and a warning |
| persist | Two conversions in a row (a second report) | No second conversion, no second definitions write |
| registry | A device bound by an equipment (alias `energy`) converted | The binding still resolves to the same data id, now in Wh |
| registry | A valid RMSVoltage and PowerFactor on a plug | `voltage` V (category `voltage`) and `power_factor` (category `generic`) added, in the table's order |
| registry | RMSVoltage `0xFFFF` only; a plug that never reports them | No data added |
| registry | A device with a battery voltage (mV) gets its first mains voltage | One `voltage`, unit V, value reset, definitions changed once (not twice); a later battery reading is ignored |
| registry | A device at 8 data gets a valid RMSVoltage and PowerFactor | Neither added, one warning each (once) |
| registry | A mains device whose battery cluster is set up later | One `voltage`, in V |
| catalog | A pairing with Electrical Measurement and Metering | Keys `state`, `power`, `energy`, `energy_total`, `current`; units Wh and kWh |
| catalog | A metering relay with everything | 7 data, inside `MAX_DATA` |
| catalog | Every text of the catalog | In `WORDS` (`energy_total`, `power_factor`, `Wh`, `V`) |
| saves | Numeric `energy` and `energy_total` reports for 59 and 60 minutes | Measures: no readings write, then one (spec 085's rule) |
| history | A plug reporting everything for a day | Series for `power` and `current` only |
| contract | `sowel_contract.rs` | Passes; the `voltage`, `energy`, `generic` rows of the subset doc match the code |
| contract | The data names test | `energy` / `energy` / Wh, `energy_total` / `generic` / kWh, `voltage` / `voltage` / V, `power_factor` / `generic`, each category in Sowel's snapshot |
| sim | The scale read of the plug through the sim | One Read Attributes request of 6 attributes (`0x0600` to `0x0605`) answered from `PLUG_SCALE`; the voltage scales applied |
| sim | Stop and restart on the same data directory, then `scenarios/plug-restart.json` | The first report gives `energy` 130 Wh (12.50 − 12.37), once |
| sim | `scenarios/plug.json` run with `--sim` | Lines `energy_total`, `mains_voltage 230.4 V`, `power_factor 0.98` |
| sim | A scenario with `voltage` 600 or `power_factor` 1.5 | Refused with a message naming the field |
| api | `GET /api/v1/devices` of the simulated plug | `energy` Wh, `energy_total` kWh, `voltage` V, `power_factor` |
| memory | `memory_worst_case.rs`, `memory_ceiling.rs` | Unchanged figures |
| Existing behaviour | `power`, `current`, the plug scenario's tests, `devices.rs`, `measures.rs` | Pass (the `energy` kWh expectations moved to `energy_total`) |

## Validation

- [x] Validate command green (`--changed`)
- [x] Agent review done
- [x] Demo on the Mac
