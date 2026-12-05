# Plan: Spec 095

A critical change (firmware, every image; docs/agents.md "effort by risk"): a Sonnet implementer
with this plan, an Opus review aimed at the risks named in spec.md (speed, diagnostics, the
ceiling's arithmetic, the CI cache). No flash: the box check is the user's next box session.

## Steps

- [x] 0. Measure before, on the branch as it is: `sh scripts/quiet.sh sh scripts/validate.sh
      --only firmware` (the size lines of every image, the job's time) and
      `sh scripts/quiet.sh sh scripts/validate.sh --only qemu` (the heap peak, the internal RAM
      minimum, the stacks' unused bytes, the script phase's peaks, from the log). Note them in the
      report.
- [x] 1. Living spec updated (spec.md's delta); `docs/memory-budget.md` (R6.1), the decision
      (R6.2), the sentences of "No longer true".
- [x] 2. Code, in the order of the feature skill:
  1. types of the core: not applicable;
  2. logic in `crates/core`: not applicable;
  3. adapters, `firmware/`: R1 and R3 in `firmware/Cargo.toml`, R2 in `firmware/.cargo/config.toml`,
     R4 in `firmware/sdkconfig.defaults`, each line with its comment (spec 095);
  4. API or WebSocket: not applicable;
  5. interface: not applicable.
  6. scripts: R5 in `scripts/lib/firmware.sh`, `scripts/validate.sh`, `scripts/box-session.sh`, `scripts/release.sh`;
     R4's `sdkconfig` check in `validate.sh`.
- [x] 3. Tests (one per row below); break the ceiling's comparison on purpose once (`-ge` for
      `-gt`) and see test 2 fail, then restore.
- [x] 4. Measure after: the same two commands as step 0; the radio image at most 3,000 KB (73 %)
      and at least 400 KB below step 0's; the QEMU figures within their limits; the figures in
      `docs/memory-budget.md`. Measured instead: 3004 KB (73 %) before the box run, 3140 KB (76 %)
      after `optimize_for_size` was dropped (366 KB below `main`), and 3236 KB (79 %) once `main`
      brought specs 101 and 102 in (2026-12-05, 41 KB under the ceiling).
- [x] 5. Docs: the roadmap row and inbox lines are written at the merge (`docs/roadmap.html`, on
      `main`, D101).
- [x] 6. `sh scripts/quiet.sh sh scripts/validate.sh --pre-merge` green; review by `code-reviewer`
      (Opus).

## Test plan

Shell functions are tested from Rust as today (`crates/host/tests/box_session_script.rs`, which
sources `scripts/lib/firmware.sh`); builds and QEMU through `validate.sh`.

| # | Module | Scenario | Expected |
| - | ------ | -------- | -------- |
| 1 | `fw_size_line` | An image of 3,355,443 bytes (the largest not above 80 % of the 4 MB slot) | `box: 3276 KB, 79 % of the 4096 KB ota_0 slot WARNING: above 75 % of the slot`, no `ERROR` (the percent is truncated) |
| 2 | `fw_size_line` | 3,355,444 bytes (the first byte above 80 %, the first that reads 80 %) | `box: 3276 KB, 80 % ... WARNING: above 75 % of the slot` followed by ` ERROR: above the 80 % ceiling of the slot` (the existing test's figure: its expected line changes) |
| 3 | `fw_size_line` | 1,048,576 bytes (25 %); 3,145,728 bytes (75 % exactly) | No warning, no error; no warning (75 % is not above 75 %) |
| 4 | `fw_size_above_ceiling` (exit 0 means above) | 3,355,443 bytes; 3,355,444 bytes; an empty file; a missing file | 3,355,443 → exit 1 (not above); 3,355,444 → exit 0 (above); empty → exit 1 (0 bytes is not above); missing → exit 2 with a message (not a pass) |
| 5 | `box-session.sh` P5 | A size line above the ceiling. No test drives P5 today (only its `--api-only` skip, `box_session_script.rs:1357`); P5's OK/KO choice on the line is a small function the test calls, in `box-session.sh` or `firmware.sh`, or P5 is driven with `SOLITE_ESPRESSIF` pointing at a fake tree whose `elf2image` writes a big file | KO, with the line `... ERROR: above the 80 % ceiling of the slot` |
| 6 | `box-session.sh` P5 | Unchanged: a line under the ceiling; `--api-only` | OK with the line; skipped `no radio build` (the existing test) |
| 7 | `validate.sh` (by hand, once) | `SIZE_CEILING_PERCENT` set to 50 in `scripts/lib/firmware.sh`, `--only firmware` | Every size line printed, then exit 1 with `validate: radio is above the 50 % ceiling ...`; restored after, not committed |
| 8 | `validate.sh --only firmware` | The four images (five builds) with R1 to R4 | Builds and lints green; QuickJS present and absent where it was; the embedded interface's marker; every `sdkconfig` check, R4's included; size lines, radio ≤ 3,000 KB |
| 9 | `validate.sh --only qemu` | The engine's run, the script phase, the update stack check in the QEMU image built with R1 to R4 | Green; peak ≤ 350 KB, internal minimum ≥ 64 KB, the stacks' and script peaks within their limits; figures noted against step 0 |
| 10 | `qemu.sh --box --storage good` (by hand, once) | The box's image with R1 to R4 boots | The two `storage:` lines and `network:` as before; no `panicked at`, no reset |
| 11 | Radio ELF (by hand, once) | `log::debug!` text of the core, e.g. `ping: no address for a device` | Present in step 0's radio ELF (`grep -ac`), absent after (R3; seen in the spec's measures: 1 before, 0 with the kept set) |
| 12 | Panic and abort diagnostics (R2, R4), by hand once | The kept radio ELF: `grep -ac 'panicked at'` (the spec's measure: 2 before and with the kept set); then a scratch QEMU image of the box's build with a `panic!` at start (as `box-session.sh`'s rollback image does, line 1382, not committed) | The string is in the ELF; the QEMU log holds `panicked at <file>:<line>` and `fw_broken` returns 0 on it. An ESP-IDF assertion is not provoked (no cheap way); its `abort() was called` comes from the panic handler, which R4 does not touch |
| 13 | `release.sh` (R5.5) | A test of the release's size step with an image above the ceiling, as the other release checks are tested (`crates/host/tests/release_workflow.rs` or the release script's own test) | The release fails with R5.5's message; under the ceiling it goes on |
| 14 | No test (named) | The CI's ESP-IDF cache downloaded once (D84), observed on the pull request | Noted in the report |
| 16 | `validate.sh --only qemu` with fat LTO and the two `#[inline(never)]` (Found while building) | Green; the engine thread's unused stack bytes (`engine stack N of 32768 unused`) noted against 3292 B on record (2026-11-27) |
| 15 | Unchanged | `cargo test -p solite-host --test box_session_script`, `--test release_workflow` | Green apart from rows 1 to 6's and 13's changes |
| 17 | `box_session_script.rs` (Found on the box) | The home group reads the 11 lists (B7.8 OK on the simulator; a page answering 500 is KO naming it); the outer run's B7.9 OK with `http stack 5 KB unused of 12 KB`, KO at 1 KB, KO on a `stack overflow in task` line | Green |
| 18 | Frames (Found on the box) | `objdump -d` of the radio ELF: `entry a1, <n>` along the worker's `GET` paths, against `main`'s and the flashed LTO image's | The deepest `GET` under 7.5 KB by the sum (12 KB stack); then the box: B7.9 at least 2 KB |

## Validation

- [x] Validate command green (`--pre-merge`)
- [x] Agent review done (Opus, firmware critical, 2026-12-05), blocking findings fixed: the setup
      hotspot's network list sorted without `std`'s stable-sort buffer on the 8 KB main task
- [x] **Merge gate, a box session** on the fat-LTO radio image (2026-12-05): the `http stack` 7 KB
      unused of 12 after a login (0.73 s) and two passes through the interface's routes, the
      dashboard's included; the `engine stack` 17 KB unused of 32 with `motion-light` running. The
      depth script on the radio image was not run: the user lifted that part of the gate on
      2026-12-05 (an inbox line)
- [x] Demo seen and approved by the user (2026-12-05): the size lines before and after, the box
      session's figures; the merge approved without the depth script
