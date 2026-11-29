# Plan: Spec 076

## Steps

- [x] 1. The prefilled partition in `qemu.sh`, run once on the Mac (mounts, no seed)
- [x] 2. The one replay of 4 + 4 in `script_phase.rs`; the four instances' gate
- [x] 3. Docs: architecture, D103, qemu.sh comments
- [x] 4. `qemu.sh` on the Mac green; the gate broken once on purpose
- [x] 5. Pull request, its CI run; the before/after below; merge

## Test plan

The firmware has no tests (its logic is in the core); the QEMU run is the test.

| Module | Scenario | Expected |
| ------ | -------- | -------- |
| qemu.sh | sim image | no `storage: formatted`, no `seed:` line; `storage: /data, <n> KB used` at boot |
| qemu.sh | `--box` | the partition formatted, as before (run once at step 4) |
| qemu.sh | the SEED list read | the five names (checked by hand: `devices.json`, `zones.json`, `equipments.json`, `recipes.json`, `sim-realistic.json`) |
| firmware.sh | four instances' peak above the limit | the run fails, naming the peak (checked by hand on a saved log) |
| script_phase | one replay of 4 + 4 | both `script sizes:` lines, figures within 2 KB of before |
| QEMU | the whole run | every gate green; the engine line unchanged |

## Validation

- [x] `sh scripts/qemu.sh` green on the Mac
- [x] `sh scripts/validate.sh --pre-merge` (the CI's run)

## Before / after

Before: run 46312747905, QEMU 421 s of firmware time (7.0 min of the job), qemu job 10.5 min.
On the Mac (QEMU, 2026-11-29, the same build of the core), before = spec 074's script phase with
the prefilled partition only, after = the one replay of 4 + 4:

| Figure | Before | After | Share (224 KB = 229,376 B) |
| --- | --- | --- | --- |
| `engine:` peak, internal minimum | 297 KB, 165 KB | 297 KB, 165 KB | |
| `motion-light` 3 instances, peak (75 % gate: 172,032 B) | 126,544 B | 126,544 B | |
| `motion-light` 4 instances, peak (new gate) | 161,532 B | 161,532 B | 67,844 B margin |
| 32 KB script, 4 instances, peak (gate) | 143,912 B | 141,920 B | 87,456 B margin |
| eight scripts' runtime (896 KB gate) | 769,904 B | 769,624 B | |
| QEMU run on the Mac, wall clock | 162 s | 150 s | |

The four instances' gate checked by hand: the saved log with the peak set to 300,000 B fails with
"four motion-light instances peak at 300000 bytes, above the 224 KB script memory limit".

On the CI, run 46316413988 (this pull request, critical: every group), all green:

| Figure | Before (spec 074's runs) | After |
| --- | --- | --- |
| Whole run | 10.6 and 8.4 min | **7.4 min** |
| qemu job | 10.5 and 8.3 min | 7.4 min (QEMU 4.0 min of it) |
| QEMU, firmware time at the last line | 421 s | **241 s** |
| rust, firmware, ui jobs | 5.7, 7.1 to 7.3, 1.6 to 2.0 | 5.6, 6.6, 1.6 |
| `engine:` peak, internal minimum | 297 KB, 165 KB | 297 KB, 165 KB |
| `motion-light` ×3 / ×4 peaks | 126,544 / 161,532 B | 126,544 / 161,532 B |
| 32 KB script ×4 peak | 143,912 B | 141,920 B |
| eight scripts' runtime | 769,904 B | 769,624 B |

No `storage: formatted`, no `seed:` line: the partition mounted with 200 KB used. The firmware job
(6.6 min) and the qemu job (7.4) are now close: the next gain would be the qemu job's own build of
the `sim,scripts` image (1.8 min) and its setup (1.6 min).
