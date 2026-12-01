# Architecture: Spec 090

## Overview

```
Electrical 0x0B04 ─▶ decode_scaled ─▶ power, current, mains_voltage, power_factor ─┐
Metering   0x0702 ─▶ decode_scaled ─▶ energy_total (kWh, 3 decimals) ──────────────┤
Power cfg  0x0001 ─▶ decode ───────▶ battery, voltage (V, device_value mV) ────────┤
                                                                                    ▼
                             Devices::measures_with (registry): the baseline is the stored energy_total
                               energy_total set ─▶ energy = Wh since the baseline (R1 rules) ─▶ updated()
                               mains_voltage / power_factor: data added at the first valid reading
                                                                                    ▼
                                              device-values.json: hourly with the measures (spec 085)
```

## Data

No new stored format. A device's data list gains up to three entries inside `MAX_DATA` = 8:

| Key | Type | Category | Unit | Made |
| --- | ---- | -------- | ---- | ---- |
| `energy` | number | `energy` | `Wh` (was `kWh`) | at pairing (cluster 0x0702); stored devices: converted at the first counter report |
| `energy_total` | number | `generic` | `kWh` | with `energy` |
| `voltage` | number | `voltage` | `V` (a battery's stays `mV`) | first valid RMSVoltage |
| `power_factor` | number | `generic` | none | first valid PowerFactor |

In RAM: nothing kept beyond these data (the baseline is `energy_total`'s value). About 120 bytes a
meter in `device-values.json`. The 24 h history, the worst-case memory test: unchanged.

## Constants

| Constant | Value | Where |
| -------- | ----- | ----- |
| `MAX_DELTA_WH` | 10,000 | `crates/core/src/devices/registry.rs` |
| `MAX_READ_ATTRIBUTES` | 4 → 6 | `crates/core/src/radio/commands.rs` |
| Mains voltage plausibility | 0 to 500 V | `crates/core/src/radio/measures.rs` |

## Files changed

| File | Change |
| ---- | ------ |
| `crates/core/src/radio/measures.rs` | `decode_scaled`: the counter becomes kind `energy_total` (3 decimals), new `mains_voltage` (RMSVoltage `0x0505`) and `power_factor` (`0x0510`, int8); `Scale.electrical` gets the voltage ratio; `scale_attributes` lists 6; the REPORTING records of R4 |
| `crates/core/src/radio/commands.rs` | `MAX_READ_ATTRIBUTES` 4 → 6: the constant (`:133`), `StateRead.attributes` (`:127`) and the local array of `queue_scale_read` (`:182`) are all sized by it |
| `crates/core/src/radio/coordinator.rs` | `Scale` triple absorbed from the read response (if it names the tuple) |
| `crates/core/src/devices/catalog.rs` | `ENERGY` in Wh, `ENERGY_TOTAL`, `VOLTAGE_MAINS`, `POWER_FACTOR`; `data_for_cluster(0x0702)`; `key_for_measure` (`energy_total`, `mains_voltage` → `voltage`, `power_factor`); `data_rank` (23 keys, 25 with `energy_total` after `energy` and `power_factor` after `current`); `WORDS`; comments |
| `crates/core/src/devices/registry.rs` | the delta in `measures_with`; the conversion of a stored kWh `energy`; the lazy add of `voltage` and `power_factor`; the unit rule for one `voltage`; `MAX_DELTA_WH` |
| `crates/core/src/history/mod.rs` | the comment of `recorded` only |
| `crates/sim/src/{devices,ncp,scenario}.rs`, `scenarios/plug.json` | RMSVoltage and PowerFactor in the plug's electrical report, `PLUG_SCALE` (a 6-tuple) gains the voltage multiplier and divisor, and the scale answer of `ncp.rs` (`0x0602..=0x0605`) gains `0x0600` and `0x0601`; the scenario fields `voltage` and `power_factor` and their ranges; `scenarios/plug.json` with voltage and power factor, and `scenarios/plug-restart.json` (the same plug, first counter report above the first run's last) for the restart demo |
| `crates/core/tests/{measures,devices,device_values,saves,history,sowel_contract}.rs`, `crates/sim/tests/devices.rs` | the plan's scenarios; existing `energy` expectations moved |
| `docs/living-spec/README.md` (also ~783), `docs/sowel-subset.md`, `docs/decisions.md` (D117), `docs/specs-index.md`, `docs/roadmap.html` | the delta, the decision, the row, the roadmap's Energy row (086a) |

## Bounds

Radio load per meter: at most 6 power and 6 current reports a minute, 1 each of voltage, power
factor and counter; 150 a minute for 10 meters at the worst, about 30 realistically.

## Reused

The scale read and its ask-again rule (spec 048), `add_data` and the first-reading add of
`tamper` (spec 009), `set_value`/`updated` (the live events), the two cadences of spec 085 (a
number is a measure), `stale_window_ms` (already Sowel's), the contract test's category check.

## Not chosen

- Computing the delta in the radio layer: it holds no state across restarts; the registry holds
  the baseline.
- Converting stored devices at load: no random source, and the readings file is matched by key.
- Per-attribute data from the reporting answer: not plumbed; the first reading does the same job.
- A separate `mains_voltage` data key: Sowel has one `voltage`, told apart by the unit.
