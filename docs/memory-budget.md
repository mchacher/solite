# Memory budget

How the Dongle Max's ESP32 memory is shared out: 2048 KB of PSRAM (in the package) and the
internal RAM (about 359 KB free at boot in QEMU). One row per item, with its bound, its worst
case, where it lives, and whether the figure is **measured** or **estimated** (and from which
source). The box is in one of two states, never both: the realistic home (350 KB in QEMU, decision D27; 300 KB on the Mac, decision D20)
or the worst case (1056 KB: 1 MiB, decision D23, and the 32 KB of Sowel's live seat, D129); the figures of the two are shown side by side, not added.

Marks: **M** measured, **E** estimated. A figure measured on the Mac has 64-bit pointers: it is an
**upper estimate** of the ESP32's 32-bit one. A figure from QEMU is the emulated box's: it has no
Wi-Fi or Ethernet driver loaded, so its internal RAM is an upper estimate too.

## What is measured

| Figure | Value | Where it comes from |
| ------ | ----- | ------------------- |
| Engine, worst case (every bound at its maximum; the colour object on each light, D51) | **1,079,649 bytes (1054 KB) with the health over time (spec 112, 2026-12-07: 30 days of the longest rows, every half hour measured, the answer built), 1,695 bytes under the ceiling of 1,081,344 bytes, which was not raised**; 1,078,037 bytes before it, and 1,077,733 bytes with Sowel's live seat and its 32 KB queue full (D129, 2026-12-05), 3,611 bytes under the ceiling raised by that 32 KB to 1,081,344 bytes; before it: peak 844 KB (864,413 bytes), 1020 KB (1,045,501 bytes; 2026-11-29, spec 077: 8 accounts with `users.json` at 4 KiB and 8 sessions now counted, 1,049,605 bytes (1,029 over the ceiling) before the zone aggregation's lookup table was sized once, which freed 4,104 bytes: **3,075 bytes under the ceiling, which was not raised**; 1,047,343 bytes before spec 077, and: spec 075: the dashboard's widgets are not held, the test fills `dashboard-widgets.json` to its 4 KiB cap (16 widgets at the longest label, icon and eight shown values) on the disk, lists, creates, patches, reorders, deletes and refuses with everything alive: **1.2 KB under the ceiling, which was not raised**; with the file at 8 KiB and 32 widgets, as first specified, the worst case read 1,052,382 bytes, 3.8 KB over, so the caps were lowered (a parsed widget holds its strings, several times its text, where an impact stays a raw text); 1,046,882 bytes before it, and: spec 071: the modes' impacts are not held, the test fills `mode-impacts.json` to its 8 KiB cap on the disk, lists, replaces, refuses and runs them: the figure did not move; spec 067: the 24 h history, 8 series full, 1.9 KB, a 1 KB ballast for the short `temperature` keys of the fixture, **1.7 KB under the ceiling, which was not raised**; 1,044,022 bytes before it, and: spec 061: 8 modes at their bounds, 6 KB more, 5 KB under the ceiling, which was not raised) with every recipe log entry at 200 bytes and the radio's and the installs' estimates, under the 1 MiB ceiling (2026-11-28, spec 058: 8 installed `motion-light` scripts, 2 instances each, each definition at its bound (`MAX_INFO_BYTES`, 8 KB, kept once), their sources not kept in RAM (kept, 8 scripts read 1,141,396 bytes, over the ceiling, which was not raised); spec 053: the bodies are 32 KB and 128 bytes each, the installs' estimate 152 KB, the instances 16 as before: 4 scripts of 4; 750 KB and 929 KB with 12 instances and a 160 KB estimate during the same day's first runs; 2026-11-27, spec 046: peak 727 KB, 880 KB; the instances are script instances of four loaded `motion-light` scripts, 4 each since spec 053 (two scripts, 8 each, before), and the Mac's counting allocator sees their Rust side only, not QuickJS's own memory, which is a line of its own below; with the native recipe the same test read 626 KB and 804 KB at the start of spec 046; 64 devices of 8 data, 64 equipments of 8 + 8 bindings, 20 log entries; 1,042,032 bytes before spec 044; Sowel's optional equipment fields at their 8192-byte total; `settings.json` 808 bytes at its longest; spec 031: the 16 lights each hold a four-field `color` object, 632 bytes each, D51) | M, Mac: `cargo test -p solite-core --features script-recipes --test memory_worst_case -- --nocapture` |
| Engine, realistic home | peak 238 KB (244,148 bytes), 243 KB (248,918 bytes) with every log entry at 200 bytes (2026-11-27, spec 046: the three instances are `motion-light` script instances, their Rust side counted: the loaded script's source and cached info, each instance's slots, state and listen set; 163 KB and 173 KB with the native recipe; the box's 300 KB ceiling, D20, holds) | M, Mac: `cargo test -p solite-core --features script-recipes --test memory_ceiling -- --nocapture` |
| Home lock held per batch of measures, realistic home, one live client listening to everything (`measures`, `recompute`, `tick`, `run_recipes`: one turn of the engine's loop; **these figures are the baseline before spec 099**, when the engine's hold included the recipes' calls: `lock_time.rs` now times the engine's turn and the recipes' units apart) | temperature report: 56 µs on average, 338 µs at most; motion report driving three `motion-light` script instances: 98 µs, 823 µs; eight instances (the most one script recipe held then, 4 since spec 053): 191 µs, 1896 µs (spec 046, release build; the native recipe read 70, 142, 56 and 98 µs at spec 027); 2026-11-30, spec 080: temperature 83 µs, 791 µs; three instances 152 µs, 1781 µs; four (the bound of one recipe) 172 µs, 1725 µs; **16 instances of 8 recipes woken by one motion report: 1339 µs on average, 1836 µs at most** (the orders queue full at 32 after the first wake, the rest refused: the figure includes that); on the box, the engine's own figure is the `load:` line below | M, Mac: `cargo test --release -p solite-core --features script-recipes --test lock_time -- --ignored --nocapture` |
| Engine under load on the box, **the baseline before spec 099** (its hold then included the recipes' calls; the `load:` line gains `recipe call` and `recipe lock` with the recipes off the lock, to read on the box) (`load:` line, maxima since boot; spec 080, 2026-11-30: the radio image of spec 080, the box's own home with one `motion-light` instance, one boot of 9 minutes captured on the serial port; at 5 minutes, one pass over HTTP: a login, pairing closed, the interface's eight reads at once) | at 4 minutes (the boot's pairing window included): lock wait 0.0 ms, **lock held 12.3 ms**, **away from the radio 19.3 ms**, save 0.5 ms; at 8 minutes, after the pass: **lock wait 5.9 ms** (the API's holds that the radio waited for; the engine's main block only, so a lower bound), the rest unchanged; save 0.5 ms because no definition changed (the 3.8 s `devices.json` save of spec 020, below, is the realistic home's; spec 082 below); `flash: 1 writes` in the boot (the boot's own) | M, box: `sh scripts/box.sh log --image radio --seconds 560`, the line after `heap:` |
| One file's save on the box (spec 082, 2026-12-01: the radio image of spec 082, the box's own home of 2 devices, `flash: <n> writes since boot (<file>, <ms> ms)`) | `devices.json` 942 ms, `device-values.json` 1023 ms, `recipe-state.json` 1029 ms: **about 1 s whatever the size** for a small file (the temporary file, its sync, two renames and a removal on the FAT); so the realistic home's readings, 6.9 KB in `device-values.json` against 94.6 KB in `devices.json`, take about **1.2 s every 10 minutes at most (states; measures every 60 minutes since spec 085) instead of 3.8 s** (**E**: 1 s fixed plus the 2026-11-22 rate of about 28 ms a KB beyond it; the realistic home's run on the box needs the measuring image, whose full-flash backup the user types) | M, box: `sh scripts/box.sh log --image radio` |
| The radio during a save, on the box (spec 083, 2026-12-01: the saves on the `saver` thread) | a `devices.json` save of 963 ms (write 115, sync 368, names 479): `away from the radio` **14.8 ms** at most (945.7 ms in the loop before), the serial buffer's highest 0 B, never full | M, box: `sh scripts/box.sh log --image radio` |
| Engine under load in QEMU (`load:` line at the end of the realistic home's scenario, no script running; spec 080, 2026-11-30) | lock wait 0.2 ms, lock held 27.6 ms, away from the radio 111.6 ms, save 92.3 ms (saves serialised, not written: the image without `flash-saves`; the emulator's time, not the box's: a trend, not a figure to compare with the box) | M, `sh scripts/qemu.sh`, `firmware/target/qemu/serial.log` |
| Share of small allocations in the worst case at its peak | 673 KB in allocations of 4 KB or less, 267 KB above, 940 KB in all: the live bytes of the whole test process at the moment of its peak, which was the 925 KB measured then (spec 025, with 16 data a device and 50 log entries) plus the 14 KB the process holds before the test starts; not measured again at spec 044's bounds, where the worst case peaks at 627 KB | M, Mac, a counting allocator split by size at the peak, run once and not kept |
| Free memory at boot, in QEMU | `memory: internal 359 KB free (largest block 160 KB), psram 2045 KB free of 2048 KB` | M, `sh scripts/qemu.sh` |
| Engine, realistic home, on the 32-bit target (QEMU, with the simulator inside) | `engine: 50 devices (50 reported), 10 zones, 50 equipments, 3 recipes; heap 151 KB (peak 274 KB); internal 233 KB free (min 135 KB); psram 1980 KB free (min 1916 KB)`: 274 KB at the highest, 151 KB held at the end, the internal RAM never below 135 KB free (2026-11-27, spec 046: no script is loaded before this line, so the home's three `motion-light` instances are kept stopped and the gate of D27, 350 KB, measures the home without them running; 312, 161 and 96 KB at spec 044 with the native recipe running; 311, 159 and 110 KB at spec 034, before the script recipes; the home's data and bindings are far under the new bounds, so the bounds change none of it) | M, `sh scripts/qemu.sh` (spec 016, decision D26) |
| Script recipes on the 32-bit target (QEMU, spec 041, 046): `motion-light` (Sowel's 1.1.2) loaded, then with 3 and 4 instances (`MAX_INSTANCES_PER_SCRIPT`, 8 before spec 053), the 3 being the realistic home's kept instances started once the script is loaded | QuickJS's own count (the allocator's real block sizes): an empty script with the shim 85.8 KB, `motion-light` loaded 110,988 bytes (108 KB), with 3 instances 143,212 bytes (peak 145,660 at the end of a call), with 4 instances 152,704 bytes (peak 161,844) on 2026-11-28, spec 053 (the 3 instances read 144,208 bytes, peak 146,648; the script `big-recipe`, 32,142 bytes of real code in `crates/core/tests/fixtures/scripts/`, loaded 139,992 bytes, with 4 instances 180,668 bytes, peak 183,828, the limit being 224 KB: the `script sizes: big-recipe` line, which the gate reads); with 8 instances 185,716 bytes (181 KB, peak 191,996; 2026-11-27, spec 046: 108,196, 137,996 and 176,404 bytes at spec 041, before the script took Sowel's validation texts and info). A call averages 8 ms in QEMU (emulated, not the box's speed); since spec 088 (2026-12-01) `motion-light` loads at 68,128 bytes, with 3 instances 91,092 (peak 92,268) and with 4 instances 97,300 (peak 116,160) (89,804, 123,964 and 133,044 before), and a call averages 6.9 ms | M, `sh scripts/qemu.sh` (the `script sizes:` line, 2026-11-26) |
| The script phase's line, QEMU | `recipes: script motion-light 15 KB source; psram +267 KB (peak +332 KB); internal +25 KB (min 78 KB free); engine stack 3292 of 32768 unused; script thread stack 7512 of 32768 unused; heap peak 535 KB` (2026-11-27, spec 045; 14 KB, +265, +329, +23, min 77, 3308 and 7548 at spec 046): `heap peak` is the whole heap (internal RAM and PSRAM, free before the engine started minus the lowest free) with the engine's 151 KB held, `motion-light` loaded and the three instances running, the scenario played again (565 KB with the depth script's runtime on top, which the gate does not read), gated at 574 KB (D27's 350 KB and the 224 KB ceiling of one script runtime, spec 046); the phase's PSRAM is the runtime of the script, the three kept instances started, the depth script's runtime and the replayed scenario, and its `script` thread (started for the phase's router call, the QEMU image having no HTTP server) has its 32 KB stack in PSRAM, as the radio image's permanent `script` thread below, so the `script thread stack` figure is a PSRAM stack's and the thread's 32 KB is not in the internal reading; since spec 088 (2026-12-01) `depth-host` also calls `state.set` with a nested value, `log` and `now()` at its deepest: main's code read 1,984 and 7,372 bytes unused there (the gate of 2,048 failed at main with that script), the bookkeeping in Rust with the native stack check 2,880 and 8,268 (a native call deeper than the script's stack less 1.5 KB is refused as a stack overflow, so `depth-host` looks up to 90 levels for the deepest one that fits); the QEMU phase also prints `script phase: admission runtime - smallest share <n> B, limit - 160 KB <n> B` (540,704 and 634,880 B: the last of the eight is admitted with 94,176 B to spare); a second line, `script phase: books of 16 instances at every bound internal RAM <KB> KB free at the lowest`, comes after the eight scripts are unloaded and 8 copies of `book-bounds.js` with 2 filled instances each are loaded (gate 64 KB; 208 KB free, a dip of 56 KB) | M, `sh scripts/qemu.sh` (2026-11-27, spec 045) |
| What one script engine costs, by part and by layout (spec 057, the study in `crates/core/tests/engine_layouts.rs` and the QEMU script phase, the `engine study:` lines): QuickJS's count, QEMU / Mac | A runtime 19,104 / 29,048 bytes; a context with the engine's intrinsics +34,340 / +48,944; the shim, with the core's own registration, in a first context +22,416 / +27,020 and in a next one +16,372 / +19,624, the Rust-side bytes included (spec 088, 2026-12-01; in a next context 15,200 B on QEMU at spec 098's start, the heap's own header counted since: `engine study: next context heap drop 39308 B, counted 39308 B, blocks 488`, the count equal to what the heap lost; before it +42,464 / +50,916 and +31,244 / +37,264, the 54 functions of the old shim and its nine natives; the first context also pays the atoms the runtime shares); an empty script with the shim 76,620 / 104,296; `motion-light` loaded 98,244 / 134,336 (113,912 / 161,096 before spec 088); one instance +6,208 on QEMU after the third (the 4th: 97,300 − 91,092; +9,080 before). Four recipes (`motion-light`, `state-watch`, `state-trigger-light`, `schedule-on-off`), one instance each: one runtime each 371,540 / 509,352; one runtime with a context each see the study (spec 088 lines) (spec 088: the recipes are loaded and not started in the study, which no longer carries a stand-in for the engine's functions). A third layout, one runtime and one context for all (the shim compiled once as a factory, each source in its own function scope), measured 213,676 / 305,112 in spec 057 and 463,992 bytes on the Mac for the catalogue's eight recipes (2026-12-01); D88 turned it down and spec 088 removed it from the study: those figures are history. QuickJS counts per runtime only | M, `sh scripts/qemu.sh`; `cargo test -p solite-core --features script-recipes --test engine_layouts -- --nocapture` (2026-11-28; the shim's lines 2026-12-01) |
| Free memory at boot with QuickJS linked, QEMU | `memory: internal 347 KB free` in the script build, 359 KB in the box's image: QuickJS's static data takes 12 KB of internal RAM | M, `sh scripts/qemu.sh`, `sh scripts/qemu.sh --box` (2026-11-26) |
| The heap's block headers under the script runtime (spec 088's review, 2026-12-01; counted since spec 098) | ESP-IDF's heap puts its own header on every block it gives, which the allocator's count (each block's allocated size) did not include until spec 098: it counts it now, `HEAP_BLOCK_OVERHEAD` 4 bytes a block (`script_alloc.rs`: a next context of the shim, 488 blocks, 39,228 bytes counted, the heap lost 41,180 at main's code: 4.0 bytes a block; QEMU's study checks the count against the heap's drop at each run). The owner of each block is no longer a 4-byte prefix of the allocator: it is in three bytes of QuickJS's own block header (`vendor/rquickjs-sys`), so the real PSRAM of the 8 scripts fell by about 4 bytes a block (the free drop of the 8 scripts, 536,128 B at main's code, 518,960 B after, blocks of the window 4,517; spec 098's own 7,442 blocks at the mix: 29,768 bytes) and the count is the same figure with the heap's headers in it instead of the prefix | counted in the 784 KB, **inside the line**; the saving of the owner's bytes is real PSRAM left free, not a lower line (the room above the 8 scripts: 203,175 B, against 171,880 B counted the same way before) | PSRAM | M, QEMU (`engine study: next context heap drop`, `script phase: 8 scripts psram free drop`, `script phase: room above the 8 scripts`) |

The worst case counts, in its peak, the HTTP bodies (4 workers of the host, 32 KB and 128 bytes each,
`api::MAX_BODY_BYTES`), the live clients' queues (`live::MAX_CLIENTS` of 4, `MAX_QUEUED_BYTES`
of 8 KB each, one batch in flight each), the orders queues, and the radio's queues by arithmetic
(48 KB, **E**: the radio is not driven by that test). The test's header lists every `pub const
MAX_*` of the core and how it is reached; a test fails when one is missing.

The accounts (spec 029, spec 077) are driven by the worst case: the first account (about 250
bytes), at most 8 sessions of about 80 bytes (`auth::MAX_SESSIONS`; each carries its account's id
and role, and the 8 are shared by every account), 10 attempt times of 8 bytes
(`auth::MAX_ATTEMPTS`) and the last login of each account (8 times 24 bytes, never written), in
RAM only: 1,152 bytes measured beside the home. The other accounts (`users.json`, at most
`auth::MAX_ACCOUNTS` in all and `auth::MAX_USERS_FILE_BYTES`, 4 KiB) are never held: a login or a
route reads the file through the impacts' storage handle, parses it (about 3 KB of strings for 7
accounts) and drops it; the test fills the file to its cap on the disk (7 accounts of the longest
names fit, 3,724 bytes), changes the first account's password (two hashes), opens the 8 sessions,
lists, refreshes, renames, deletes, creates and refuses one past the cap. The password hash keeps under 1 KB
on the stack of the HTTP worker that runs it (inside its 12 KB, 10 KB before spec 095), nothing on the heap that grows; it
takes 1.1 to 1.4 s on the box (**M**, a login timed on the box on 2026-11-25, the request whole;
the CPU ran at 160 MHz then; it runs at 240 MHz since spec 041, D77, so a login is now
faster, not timed again).

The backup's key derivation (spec 035) is ten times that (100,000 iterations; under a second on
the Mac), run in slices that pause 10 ms every 5,000 iterations so the task watchdog is fed. On
the box it is about 11 to 14 s (**E**, ten times the login's 1.1 to 1.4 s, the same algorithm,
equal on the Mac). The one box export measured, on 2026-11-25 on an HTTP worker's stack, took 70 to
88 s from the request to the panic at its first file read: a gap with the estimate whose cause is
not known (the login runs on the same kind of PSRAM stack, so the stack's place alone does not
explain it). Each derivation logs `backup: key derived in <n> ms (<iterations> iterations)`,
which splits the derivation from the rest of the request: the box check reads it. Its states
stay on the `backup` thread's stack, inside its 10 KB.

## PSRAM, 2048 KB

| Item | Bound | Worst case | Where | M / E |
| ---- | ----- | ---------- | ----- | ----- |
| The engine: devices, zones, equipments, recipes, events, live queues, orders, largest answer, save path | the core's `MAX_*` (`devices::MAX_DEVICES` 64, `zones::MAX_ZONES` 32, `equipments::MAX_EQUIPMENTS` 64, `recipes::MAX_INSTANCES` 16, ...) | 1056 KB (ceiling: 1 MiB raised once by the 32 KB of Sowel's live seat, D129, 2026-12-05; measured 676 KB, spec 044). Realistic home: 300 KB (ceiling; measured 173 KB), shown beside, not added | Large allocations in PSRAM; small ones first in internal RAM, see below | M |
| Transport buffers outside the core: the HTTP server's and the WebSocket's read and write buffers | 4 HTTP workers, `live::MAX_CLIENTS` 4 page clients and `SOWEL_SEATS` 1 for Sowel (plus one replaced Sowel socket until the server drops it, inside the server's 12 connections), about 8 KB each | 72 KB | PSRAM | E, from the ESP-IDF HTTP server's default buffer sizes; the box holds no `tungstenite` buffers (the Mac host's WebSocket library): its WebSocket is ESP-IDF's, inside the server's own buffers; the request head's scratch, `CONFIG_HTTPD_MAX_REQ_HDR_LEN` 4096 (1024 before spec 035, for the backup's password header), held by ESP-IDF's server (one per server as far as the sources are remembered, not per socket): at most 3 KB more, inside the 72 KB (E, not read in the sources here) |
| The radio image's HTTP body buffers: one per worker, `MAX_BODY_BYTES` + 1 each, allocated once in PSRAM (spec 023) | 4 workers × (32 KB + 128 bytes) (spec 053: 16 KB before) | 128 KB, **not added**: the engine's worst case already counts 4 bodies of 32 KB (above); beside the realistic home, which does not count them, they add 128 KB | PSRAM | E, from the bound |
| The radio image's HTTP workers' stacks (`CONFIG_SPIRAM_ALLOW_STACK_EXTERNAL_MEMORY`, spec 023; 12 KB each since spec 095, 10 KB before) | 4 workers × 12 KB | 48 KB | PSRAM | E, from the setting |
| One TLS session at a time (mbedTLS, buffers in PSRAM by `CONFIG_MBEDTLS_EXTERNAL_MEM_ALLOC`): the release check and pull of spec 039, through ESP-IDF's HTTP client; the 409s of the core forbid a second session (a check, a pull, the automatic check, a recipe job, a catalogue refresh: one job at a time, spec 042) | 1 session; default 16 KB input and 16 KB output records | 64 KB (about 40 to 50 KB steady, more during the handshake that parses a certificate) | PSRAM | E, ESP-IDF and mbedTLS documentation figures; the on-box check of spec 039 reads the internal RAM minimum during a check, and this row is filled from it |
| Update: the one 4096-byte chunk buffer of the OTA thread, allocated once (spec 032); the image is streamed and never held whole, and ESP-IDF's flash write copies from PSRAM through its own internal bounce buffer | 1 update at a time (`update::CHUNK_BYTES`) | 4 KB | PSRAM | M for the core's part (1 MB through a counting fake peaks at under 5 KB of heap), E for the box |
| Backup (spec 035): one job at a time (export or restore), each with one 4096-byte chunk buffer on the heap (`backup::CHUNK_BYTES`; the box's export holds two, the archive reader's and the HTTP server's send buffer, `http_server.rs`) and the manifest (under 8 KB, `MAX_MANIFEST_BYTES`; a restore also keeps the account and link texts it checks, 4 KiB and 256 bytes at most); the archive is streamed and never held whole; the hash, MAC and cipher states and the key derivation (under 1 KB in all) are on the stack of the `backup` thread that runs the job (internal RAM, see the internal RAM table) | 1 job (`backup::MAX_FILES` 22 files, 2 MiB at most) | 10 KB | PSRAM | M for the core's part (a 1 MB archive through counting fakes peaks at about 5 KB of heap exported and about 10 KB restored, `full_backup_memory`, bound 32 KB), E for the box |
| Script recipes (spec 041, D74, spec 058, D88): one QuickJS runtime for the engine, in PSRAM through the firmware's allocator (`script_alloc.rs`), a context for each script recipe (up to `MAX_SCRIPT_RECIPES` 8, `MAX_INSTANCES_PER_SCRIPT` 4 instances of each, 16 in all), the runtime held to `SHARED_MEMORY_LIMIT` (784 KB since spec 098, D123: 896 KB less the saving of spec 088 rounded down, 112 KB; 780 KB with 36 KB of books beside it from spec 088, D115, 896 KB before) and each recipe to a share of `SCRIPT_MEMORY_LIMIT` (224 KB) by the allocator's count (the owner of each block in three bytes of QuickJS's own block header, the heap's own block header counted with each block); the instances' books (Rust heap: 27,632 B for 16 instances at every bound on the Mac) are charged to their recipe's share and to the runtime's count, inside the 784 KB, and the engine keeps no copy of an instance's state (16 states of 512 B, 8,188 B at the bounds, were held a second time before spec 098); an installed script's source (`MAX_SCRIPT_BYTES` 32 KB) is not kept: its file on the data partition (`scripts/<id>.srs`, at most 8 of 32 KB and a header each) is read again when a context is rebuilt; a context empty of any recipe is kept first (about 36 KB on the Mac) | 8 shares under 784 KB for the runtime, the books included | 784 KB for the runtime with the books and the heap's block headers inside (ceiling, `memory_worst_case_checks.rs`'s own line for the scripts' share; `motion-light` with 4 instances 131,508 bytes; the 32 KB script with 4 instances 139,652 bytes, peak 143,052; the 8 scripts together (the 7 of the catalogue and the 32 KB one, one instance each and 4 for the 32 KB one, on synthetic equipments, QEMU, 2026-11-28, spec 058): runtime 779,064 bytes of 917,504 before spec 088 (the step-2 baseline, 2026-12-01), 595,672 bytes of 798,720 after it (the shim's bookkeeping in Rust: 158,804 bytes less for the same 8 scripts) and 599,641 bytes of 802,816 after spec 098 (the books of the mix, 3,845 bytes, counted in it; the heap's headers replace the 4-byte prefixes, block for block), shares 103,656 (motion-light), 147,908 (the 32 KB script, 4 instances), 79,660, 72,708, 79,792, 83,800, 83,592 and 66,152; the owner of each block was a 4-byte prefix of the allocator (9,413 blocks, 37,652 bytes before spec 088, 7,442 blocks, 29,768 bytes after it): in QuickJS's own header since spec 098, a side table of 8 bytes an entry would have been 59,536 at least; the empty context kept first 26,276 bytes; once the 8 are unloaded the runtime holds 7,688 bytes beyond that context (atoms and tables QuickJS never shrinks), no book and no block under an unknown owner; internal RAM 94 KB free at the lowest while they load and run, **counted in both states** | PSRAM | M in QEMU (the `script phase: 8 scripts` lines); the Mac's 64-bit figures: 8 scripts with 16 instances 1,552,704 bytes of 1,835,008 |
| The slots of `state.slots` (spec 089, D116): a save streams the saver's chunks into the slot, one sector at a time, the first sector's bytes kept until the end (the header, its length and CRC, written last); the kept file's FatFS object and the mount's 8 file slots (`max_files`: `state.slots`, `energy.slots` and `health.slots` kept open, the probe's `probe.slots` while it runs, a save's `.tmp`, an API read, a backup's staging and its source; 4 more than before spec 089) | 8 KB during a save; about 4.6 KB per file slot | 8 KB transient; about 18.6 KB more held (the kept `energy.slots` adds its file slot, spec 096, and the kept `health.slots` one more, spec 112) | PSRAM (the payload); internal RAM or PSRAM as ESP-IDF allocates the file objects | E; QEMU's internal RAM minimum checks the floor; on the box (2026-12-01) a save of `recipe-state.json` 472 ms (sync 0, names 0) against 1029 ms through `.tmp` and renames, the file's making once 12.5 s |
| The energy counters (spec 096, D121): at most `MAX_ENERGY_METERS` (5) meters of 104 bytes (the room taken with the first), the ids of the equipments that qualify and are not counted (16 bytes each, at most 64, none in a home that counts all it qualifies), `energy.json` written a meter at a time (a chunk of about 330 bytes, at most 8,128 bytes in all), one write is one 4 KB sector of `energy.slots` (16 KB, made at the first write, kept open) | 5 meters, 8,128 bytes | 0.5 KB held, 0.4 KB transient; 16 KB of flash; at most 48 sector writes a day plus a few for stops, flushes, restarts for an update and meters placed (about 91 erases a sector in 10 years, of about 100,000); the engine's worst case went from 1,048,045 to 1,048,141 bytes with the 5 meters and a 400-byte ballast for the keys the rule does not force (margin 435 bytes under 1 MiB), the realistic home with 2 meters stays under 300 KB | internal RAM or PSRAM as the allocator gives (blocks of 512 bytes or less go to the internal RAM) | M, Mac: `memory_worst_case.rs`, `memory_ceiling.rs`; the box's `flash:` lines at its next session |
| Sowel's live seat (D129, 2026-12-05): one more client of the hub beside the four pages', opened with the token of the Sowel the box is attached to, its queue bounded at `live::MAX_SOWEL_QUEUED_BYTES` (32 KB, the pages' 8 KB) with one event in flight; the engine's worst case went from 1,047,653 bytes (923 under 1 MiB) to 1,077,733 bytes, Sowel's queue full of events the pages do not listen to (Sowel picks its own topics, so nothing is shared with them) and one event in flight: **3,611 bytes under the ceiling, raised by the seat's 32 KB to 1,081,344 bytes** (the first raise; every earlier bound was paid for without one) | 1 client, 32 KB | 32 KB at the bound, plus the event in flight | PSRAM (the texts over 512 bytes and the queue's slots; the small texts in internal RAM as the pages') | M, Mac: `memory_worst_case.rs`; the box's `heap:` line at its next session |
| The table of known models (spec 097, D122): 9 entries in flash (about 1 KB), no RAM; no index is kept per device (the entry is looked up by model text where it is used, a few short compares), a model's reading builds one transient list of at most 17 measures per frame; the engine's worst case with spec 096 and 097 is 1,048,269 bytes (margin 307 bytes under 1 MiB); with spec 098's state kept once, 1,047,653 bytes (923 bytes under) | 9 entries, 12 model ids | 0 KB held, under 1 KB transient | flash | M, Mac: `memory_worst_case.rs` |
| The recipes' kept state and log (spec 066, D93): `recipe-state.json`, read once at the start (the text, at most `MAX_KEPT_FILE_BYTES` 128 KB, and its array of raw entries, freed when the start ends) and written in chunks of 4 instances; each instance holds its restored state (at most 512 bytes) until its first start | 128 KB + 128 KB at the start only; 30 KB per chunk written; 8 KB resident until the instances start | 256 KB transient (not added: the start runs before any script or request, and the engine's ceiling is not raised; `memory_worst_case.rs` and `memory_ceiling.rs` stay green) | PSRAM | E, from the bounds (111 KB of file at the worst); the box's start with a full file is to read once on the box |
| Recipe installs (spec 042, D78): the catalogue read whole while it is parsed (`MAX_CATALOGUE_BYTES` 32 KB) and held as typed entries (`catalogue::Entry`, with the texts of each language typed, unknown fields dropped) with at most 32 entries (`MAX_ENTRIES`), parsed once per read and never again when a request asks (spec 056), and the signed file held whole to be checked and loaded (`MAX_FILE_BYTES` 32 KB and a header, plus its 32 KB source) for the length of a job, one job at a time (`Releases`' mark) | 32 KB + 32 KB + 32 KB | 160 KB in `memory_worst_case.rs` (`INSTALL_ESTIMATE_BYTES`, rounded up from 114 KB with the files at 32 KB: 128 KB before spec 053, added to the engine's peak there), **not added** to the 2030 KB below: the arithmetic is 18 KB under, and the install's own admission rule (the runtime's room of 160 KB plus a 512 KB reserve free in PSRAM) refuses a recipe when the margin is that thin | PSRAM | E, from the bounds; the PSRAM free is read before each install, not assumed |
| The health over time (spec 112, D140): 48 half hours of 16 bytes (`trends::HEALTH_POINTS`, a fixed ring inside the home), at most 30 day records of about 56 bytes (`trends::MAX_HEALTH_DAYS`, each with at most `MAX_NAMED_RESTARTS` reasons), today's; `health.json` at most `MAX_HEALTH_FILE_BYTES` (8,128), read once at the start; the answer of `GET /system/health` about 6 KB, built per request | 48 points, 30 days | 1,612 bytes in the engine's figure above (the worst case fills both and builds the answer) | PSRAM (the home) | M, Mac |
| Flash written by the health days (spec 112) | `health.slots`: two slots of 2 sectors (16 KiB), made at the first close; one slot written once a day (one more at a stop that saves) | 1 write a day | flash | M, Mac (`health_trends_home.rs`); box: `flash:` +1 at the day's close |
| The 24 h history (spec 067, D94): 8 series of 48 half-hour means of 4 bytes, packed (`history::MAX_HISTORY_SERIES`, `MAX_HISTORY_BUCKETS`), in RAM, never written to flash | 8 series, 48 buckets | 1.9 KB, in the engine's figure above (the worst case fills the 8 series with 50 half hours of reports) | PSRAM (and internal RAM: the series are small allocations) | M, Mac |
| Margin | | the rest | PSRAM | |

Arithmetic, worst case: engine 1056 + transport 72 + workers' stacks 48 + TLS 64 + update 4 + backup 10 +
scripts 784 = 2038 KB, margin 2048 − 2038 = +10 KB before the three permanent stacks of PSRAM that this sum left out (spec 099 counts them): the `api` thread's 16 KB (spec 099), the `script` thread's 32 KB (since spec 045) and the `health` thread's 6 KB (since spec 081), so 2038 + 16 + 32 + 6 = 2092 KB and the margin is **−44 KB**: below zero once spec 099 met Sowel's live seat and queue (+32 KB, D129) and spec 095's workers (+8 KB), on 2026-12-05 (+4 KB at spec 099 alone, +18 KB on `main` before the three stacks were counted; +26 KB at spec 088 before the three stacks, with the scripts at 816 KB; −54 KB before it, with the scripts at 896 KB; 330 KB with 2 runtimes, before spec 053): the worst case fits the PSRAM on paper, by `L − 54` KB with `L` = 112 KB, the saving of spec 088 (D115, 128,320 B rounded down to 16 KB), the books now inside it (D123). A script of 32 KB with 4 instances holds 184 KB at its peak, and the admission rule below refuses a recipe the runtime or the PSRAM cannot hold (the runtime under its limit less 160 KB, and 160 KB plus a 512 KB reserve free in the PSRAM). Realistic home: 300 + 64 + body buffers 128 + 40 + 64 + 4
+ 10 + scripts 784 = 1394 KB, margin 654 KB. The scripts' 784 KB is a ceiling counted in both states, though only
the script recipes loaded take their memory. The realistic home
fits, and so does the worst case (the line above). The engine's small allocations land in internal RAM first (next section), so the
PSRAM really used is lower than this sum and the margin larger.

## Internal RAM

`CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL=512` keeps allocations of up to 512 bytes in internal RAM (4096 before spec 056, D86), and
`CONFIG_SPIRAM_MALLOC_RESERVE_INTERNAL=65536` keeps 64 KB of it for the network stack and DMA
buffers. When the internal RAM is full, a small allocation falls back to PSRAM; the reserve is
never taken by an allocation that may go to PSRAM.

| Item | Worst case | M / E |
| ---- | ---------- | ----- |
| Free at boot | 359 KB (the box's image; 347 KB in the radio image and the script build, below) | M, QEMU (upper estimate) |
| Network stack of the larger of Wi-Fi and Ethernet: Wi-Fi station and lwIP, default buffers | 70 KB (50 to 70 KB documented) | E, ESP-IDF |
| Ethernet (spec 109): EMAC DMA buffers (10 receive and 10 transmit buffers of 512 B, `CONFIG_ETH_DMA_*` in `sdkconfig.radio.defaults`) and the driver | about 10 KB of buffers plus the driver, **not added**: only one link is active, the budget takes the larger (Wi-Fi); a Wi-Fi boot frees them after the cable test, with the MAC and PHY objects that hold them (esp-idf-svc's drop leaves those, D138). Measured on 2026-12-06, a Wi-Fi boot after the cable test with only the driver dropped: internal RAM 80,655 B free, lowest 79,956 B, against 92 to 96 KB on a plain Wi-Fi boot (about 13 KB left held, the reason of the objects' delete). The Ethernet boot's lowest is not measured | E, the probe's settings; M, the box (2026-12-06) |
| Task stacks: main (8 KB, `CONFIG_ESP_MAIN_TASK_STACK_SIZE`), 4 HTTP workers, the radio loop (24 KB since spec 099, 32 KB before), the WebSocket writer | 56 KB (64 KB before spec 099: the engine's stack 8 KB smaller) | E, usual ESP-IDF stack sizes; the firmware sets only the main task's stack |
| The radio image: the engine thread's stack (24 KB since spec 099, D124; 32 KB before) and the UART's two rings (4 KB receive, 1 KB transmit), all internal RAM | 29 KB, inside the 56 KB of task stacks above for the stack; no script runs on this stack since spec 099 (the `script` thread's, below): the loop and the realistic home's load use 12,552 bytes of it in QEMU (2026-12-02: 20,216 of 32,768 unused, the sim image's engine thread), so 16 KB left 3,832 bytes unused, 300 below the gate of 4,096, and the stack is 24 KB (the internal saving is 8 KB, not the 16 KB the spec hoped for); before spec 099, measured on the box: engine stack 27 KB unused of 32 KB, receive ring highest use 262 B of 4096 B; a script recursing to its stack limit on it left 5808 bytes of 32 KB unused in QEMU (2026-11-26) | E (set in `firmware/src/radio_engine.rs` and `radio_uart.rs`), M for the use (2026-11-22) |
| The radio image's OTA thread's stack (spec 032): every flash call of an update and the probation's tick, in internal RAM for the whole run because the flash cannot be written from a PSRAM stack; it never runs the signature check (the `update` thread does) | 6 KB, **not added**: one more thread inside the 64 KB of task stacks above, and the 99 KB left below absorbs it; the box run of spec 032 reads the internal RAM free after an update. Its heaviest call, ESP-IDF's image check at the end of an installation (`esp_ota_end` runs `esp_image_verify`), used 2.45 KB of a stack in QEMU (2026-11-25, on the running image) | E, from the setting in `firmware/src/ota.rs`; M in QEMU for the image check |
| The radio image's `update` thread's stack (spec 032, D60): an update's installation runs on it (the body read, the header's Ed25519 check, the image's SHA-256, the answer), because the signature check needs about 9 KB of stack and an API worker has 12 KB with its own frames (10 KB when the box overflowed on 2026-11-25); started for the request and ended with it; it logs `update: thread stack <n> of 16384 bytes never used` at its end | 16 KB during an update, **not added**: the 99 KB left below absorbs it; a request whose thread cannot get the block answers 503. Simultaneous uploads each take their 16 KB before the second is refused 409 (at most 4, one per worker, 64 KB for a moment). The whole installation used 9.8 KB of an Xtensa stack in QEMU (a bare thread 0.76 KB, the signature check alone 9.2 KB); the QEMU run's check (three installations on this thread) leaves 5940 of 16384 bytes unused and fails below 2048 | E, from the setting in `firmware/src/job_thread.rs`; M in QEMU (2026-11-25) |
| The radio image's `backup` thread's stack (spec 035, D59): an export or a restore runs on it, because every flash access, a read too, turns the caches off, which ESP-IDF refuses from a PSRAM stack (the API workers'); started for the job and ended with it, one job at a time (the `impacts` thread of spec 071 can run beside it); it logs `backup: thread stack <n> of 10240 bytes never used` at its end | 10 KB during a job, **not added**: the 99 KB left below absorbs it; a job whose thread cannot get the block answers 503 | E, from the setting in `firmware/src/job_thread.rs` |
| The radio image's `impacts` thread's stack (spec 071, D98, spec 075, D128): every call of the impacts' storage handle (`JobStorage`): the reads and writes of `mode-impacts.json`, `dashboard-widgets.json` (the dashboard's five routes and the drop of an equipment's or a zone's widgets), `users.json` (a login, the accounts' routes) and the energy file's removal (a zone page's modes, a mode's answer, an impact set or removed, the read when a mode turns on) runs on it, because the flash cannot be touched from a PSRAM stack (the API workers', the `script` thread's); **one thread made at boot, for the whole run** (D128), the calls handed to it through a channel of one call, one at a time (each call already held the home's lock): a thread started and joined for each call lost 176 bytes of internal RAM for good (below); it logs `impacts: thread stack <n> of 10240 bytes never used` at each new low | 10 KB **added**, permanent (a line of the sum below; before D128 it was held during each call only); QEMU's check, a write then 200 reads: **7244 of 10240 bytes unused**, 0 bytes of internal RAM lost over the 200 calls (2026-12-02); when the boot cannot make the thread it is logged and every call fails (a change answers 500, a read gets no impacts) | E for the size, M in QEMU for the use (`firmware/src/storage.rs`, `JobStorage`) |
| The radio image's `script` thread's stack (spec 041, D74; in PSRAM since spec 045, D83; the recipes' task since spec 099, D124, on core 1 at priority 2, below the engine): every call into a script runs on it (an event, a timer, a create, an update, a settle, a validation, a load, a swap, an unload), no lock held, the JavaScript stack alone being 16 KB. **One thread made at boot, for the whole run**, its work handed to it through a mutex and a condvar (`TaskInbox`): a thread started for each request needed a free internal block of 32 KB each time, which the fragmentation of the internal RAM could refuse for every write (503). Its stack is in PSRAM (`MALLOC_CAP_SPIRAM`, as the API workers'; nothing it runs touches the flash, `storage.rs` refuses a flash call from a PSRAM stack, and an installed script's file read again goes through the `impacts` thread, `JobStorage`) | 32 KB of PSRAM, **0 of the internal RAM** (spec 045: the line of the sum below is gone, and the 44 KB internal minimum seen on the box with two script recipes is 32 KB higher at its lowest, during a recipe job, and about 12 KB higher with no job, the permanent `recipe` thread's 20 KB being held; its box figure is in spec 045's result); measured in QEMU running the router's create of an instance whose `start` recurses to the stack limit and calls the engine at its deepest, started by this thread: 7788 bytes of the 32 KB unused (2026-12-02; 7512 before spec 099, with the router's frames on it) | M in QEMU, from the setting in `firmware/src/scripts.rs` |
| The radio image's `api` thread's stack (spec 099, D124): the handler of every non-`GET` `/api/v1/*` request but the account's (`/api/v1/auth/*`, which stay on the worker) runs on it, one at a time (the router's frames above the request's body; a write of a recipe instance comes back from it as a ticket for the worker to hand to the `script` thread), because a body at the router's depth guard (16 levels) needs 10,128 bytes, more than a worker's 10 KB leaves. **One thread made at boot, for the whole run**, core 0, PSRAM, a channel of one job (a channel of none livelocks between priorities on one core) | 16 KB of PSRAM, **0 of the internal RAM**; measured in QEMU on a probe stack of 96 KB (2026-12-02): the router's create of the depth script used about 4 KB, a body of a recipe write nested at the guard's 16 levels 10,128 bytes in all: 6,256 bytes unused of 16 KB (gate 4,096); without the guard a body nested 127 levels needed 65,232 bytes | M in QEMU (`firmware/src/script_phase.rs`), the setting in `firmware/src/scripts.rs` |
| The radio image's supervisor record (spec 036): 24 words of 32 bits, in the ESP32's RTC slow memory (`.rtc_noinit`), not in the internal RAM or the PSRAM; no heap, no flash; one `Mutex<Supervisor>` of a few hundred bytes; no new thread (the OTA thread's one-second tick runs the supervisor's tick) | 96 bytes of RTC memory | E, from the bound |
| The radio image's `update-check` and `update-pull` threads' stacks (spec 039, D68): a check or a pull runs on one (the automatic check runs on the permanent `recipe` thread, D133, unless that thread could not start) (the manifest, the redirects, the TLS handshake, the download, then for a pull the installation of D60), because ESP-IDF's TLS runs in the calling task and the handshake and the signature check each need more than a worker's 12 KB; started for the job and ended with it, one at a time; each logs `<name>: thread stack <n> of 20480 bytes never used` at its end | 20 KB during a job, **not added**: one more thread inside the 64 KB of task stacks, the 99 KB left absorbing it; a job whose thread cannot get the block answers 503 (the automatic check logs it). The size is by reasoning (ESP-IDF's HTTPS examples give such a task 8 KB, the installation's Ed25519 check 9.2 KB runs after the handshake, never nested in it); QEMU measures the pull on this thread, with one cut and its resume (spec 040: the resumed request touches an 8 KB array standing for the handshake): **8336 of 20480 bytes unused** (2026-11-26, one pull of a 64 KB file through one redirect, cut after 40 KB; the check fails below 1024, the deepest point being the resumed request with its 8 KB stand-in, so 1024 bytes are what is guaranteed beside a handshake of 8 KB at that depth; the real handshake is not in it); it measured 9412 unused without the resume and the stand-in, when the check failed below 8192. A resume keeps two ETags of at most 256 characters each (`MAX_ETAG_CHARS`) and no other state: the same installation continues. The handshake's share is read on the box | E for the size, M in QEMU for the core's part (2026-11-26), the handshake's on the box |
| The HTTP client's two buffers (spec 039 R8): 4096 bytes to receive (GitHub's redirect `Location`, a signed address of several hundred characters, is over the client's default 512) and 1024 to send, allocated by `esp_http_client` for a check or a pull and freed with it; both over `CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL` (512 since spec 056, so in PSRAM; internal RAM at 4096); only the client's small structures stay internal | 5 KB for the length of a job, one session at a time, in PSRAM since spec 056 (internal RAM at 4096), **not added** | E, from the setting in `firmware/src/fetch.rs` |
| The radio image's `recipe` thread's stack (spec 042, R6.3): an install, an update, an uninstall, a catalogue refresh or the hourly automatic check (its manifest then its catalogue, D133) runs on it (the download, the checks, the write and the removal of an installed script file), because the flash is never touched from a PSRAM stack and ESP-IDF's TLS runs in the calling task; **one thread made at boot, for the whole run** (spec 045, D83), the jobs handed to it through a channel, one at a time (`Releases`' mark), excluded by the core from a pull, an upload, a backup and a factory reset; a block of 20 KB that is whole at the boot cannot be refused to a job by the fragmentation any more (when the boot cannot make it, it is logged and every recipe job answers a thread made for each job, as before spec 045); it logs `recipe: thread stack <n> of 20480 bytes never used` after each job. Before a job the core asks the internal RAM for 16 KB for mbedTLS's 8 KB and the HTTP client's small structures (its 4 KB and 1 KB buffers are in PSRAM since spec 056), rounded up, else 503; an uninstall asks for nothing | 20 KB **added**, permanent (a line of the sum below; the per-job 20 KB block of spec 042 is gone, so the job's own need falls from 36 KB to 16 KB); QEMU, which makes a thread per job, measures its install step (the whole install and uninstall through an in-memory fetcher on this thread; the check fails below 2048 bytes unused): an install, with the catalogue read, the download and the signature check, leaves **8908 of 20480 bytes unused** (11.6 KB used, 2026-12-02), an uninstall 17176; the run prints the least of its four jobs, not the last line, which is an uninstall's. The script steps of a job run on a `script` thread in PSRAM (11.3 KB of its 32 KB used by the load), not on this stack | E for the size, M in QEMU for the core's part, the handshake's share on the box |
| The mDNS announce (spec 102, increment 110b): ESP-IDF's `mdns` component, one task of 4 KB of stack (`MDNS_TASK_STACK_SIZE`), its services, TXT items, records and packet builder's allocations; the radio image puts the task's stack and those allocations in PSRAM (`CONFIG_MDNS_TASK_CREATE_FROM_SPIRAM`, `CONFIG_MDNS_MEMORY_ALLOC_SPIRAM`, `sdkconfig.radio.defaults`; the task never touches the flash, D59), so what stays internal is its lwIP sockets and the kernel objects of the task | about 4.5 KB of PSRAM held, permanent; under 1 KB of internal RAM (E); **the box's `heap:` line at the next session is the figure, and the user's go/no-go** (the announce is dropped if the internal minimum falls under the 64 KB floor, D23) | E, from the component's Kconfig (1.8.2) and ESP-IDF's documentation; M on the box at the next session |
| The radio image's `saver` thread's stack (spec 083): the periodic saves of the files (every flash read and write, so internal RAM, D59) run on it, ticked every 200 ms, so the engine's loop keeps reading the radio while a file is written; **one thread made when the engine's loop starts, for the whole run**, never freed, on core 0, on the task watchdog; it logs `saver: thread stack <n> of 12288 bytes never used` once an hour and at its stop | 12 KB **added**, permanent (a line of the sum below: the box ran about 113 KB free, 88 KB at its lowest, before it, so about 76 KB at its lowest after it, against the 64 KB floor of D23); nothing in it grows | E for the size, M on the box for the use (to read after the first run) |
| The worst overlap of the job threads' stacks: a pull (20 KB), an upload (16 KB) and a backup (10 KB) at once, each answered by its own thread (the `script` and `recipe` threads are permanent, counted on their own lines above) | 20 + 16 + 10 KB = 46 KB of the 99 KB left (a pull and an upload exclude each other, 409, so the worst case that can happen is a pull or an upload with a backup: 35 KB); a pull, an upload and a backup are the worst overlap allowed | E, from the settings |
| mbedTLS, its small internal allocations | 8 KB | E |
| The radio image's setup hotspot (spec 101, D127), open only inside the 10 minutes after a power-on and returned when it closes: ESP-IDF's access point, its DHCP server and one station's state (about 8 to 12 KB), the captive DNS's socket and buffers (about 1 KB; its `wifi-dns` thread's 4 KB stack is in PSRAM), and, for the second a scan's end lasts, the driver's list of the access points heard (about 100 bytes each: 3 KB at 30 networks, 10 KB at 100; read, at most 40 records into a heap buffer of about 3.2 KB, then freed by the read). **9 to 13 KB while open, up to 10 KB more at a scan, not added to the line below** (it replaces nothing of the station's: it is temporary). The lowest internal RAM is estimated at 89 KB at rest with the hotspot open (the box read 102 KB with Wi-Fi up and one script at rest, spec 041), about 75 KB with a phone on the page, 65 KB at the floor if a scan of 100 networks and the page's load meet, and about 61 KB during the 2 minutes after a join if the home's page loads then (the station's 74 KB lowest less the hotspot's 13 KB). The box check reads the `heap:` minimum with the hotspot open, a phone on the page and a Refresh (gate: at least 64 KB), and during the linger with the home's page loaded; if the linger is under 64 KB, the station serves only once the hotspot is closed. The PSRAM: the portal's list of 20 networks (about 1 KB) and the DNS stack (4 KB). `CONFIG_LWIP_MAX_SOCKETS` goes from 16 to 18 (the DNS socket and a spare), a few hundred bytes of socket table | 9 to 13 KB while open | E until the box measures it |
| QuickJS's static data in the radio image (spec 041): linked in, it takes 12 KB of internal RAM from the boot (347 KB free in the script build against 359 KB in the box's image) | 12 KB | M, QEMU (2026-11-26) |
| The script recipes' small blocks on the Rust side (spec 041): a loaded script recipe keeps its info as one JSON text, an instance its slots' ids, its state and its motion sensors (no copy of its listen set: the engine holds it); every block of 512 bytes or less goes to the internal RAM (4 KB or less before spec 056) | About 4 KB per loaded script recipe (30 KB before, its info kept twice as `Value` trees; a text only since the definition's trees are no longer built at load or served, below), 3 to 5 KB per instance (5 to 6.5 KB before); `MAX_INSTANCES` (16, all recipes) script instances would hold up to about 80 KB, **not added**: the measured figures below are the reading, and past the reserve the small blocks spill into PSRAM; since spec 088 the instances' books join them (handlers of 6 bytes, timers of 24, each alias once, the state, `book.rs`, at most 1,728 bytes at every bound, of which 512 are aliases (the bound of spec 088: 512 bytes in all): 27,632 B for 16 instances by their capacities; the engine's peak grows by 25,578 B with them (spec 098: it kept a second copy of each state, 8,188 B more, until the state was kept once), and they are charged to their recipe's share, inside the 784 KB, although a block of 512 bytes or less lands in the internal RAM on the box: one rule, conservative, the margin of the arithmetic above is a floor) and each context's one native function (about 24 bytes on the Mac, 1 KB of heap blocks measured on QEMU); QEMU's internal RAM with the 8 scripts: 94 KB free at the lowest, a dip of 160 KB (94 and 161 KB before) | M, QEMU with a counting allocator (2026-11-26) |
| Left for the engine's small allocations and the rest, before the reserve | 359 − 70 − 56 − 8 − 12 − 20 − 12 − 10 = 171 KB (163 KB before spec 099) | |
| Reserve kept for DMA and the network stack | 64 KB | settings |
| **Left for the engine's small allocations** | 171 − 64 = **107 KB** (99 KB before spec 099), pessimistic by up to 64 KB: Wi-Fi's own internal allocations (the 70 KB above) draw from the reserve, so the reserve and the network line are partly counted twice | |

This is the tight resource. At the 4 KB split of spec 025, about 70 percent of the worst case's bytes at its peak (673 of 940
KB live at the peak) were allocations of 4 KB or less; applied to the realistic home's 187 KB, about 130 KB would
go to the internal RAM first (**E**, by that ratio). The share at the 512 split of spec 056 is not measured. It does not fit the 99 KB with the
estimates above (the `script` thread's 32 KB took the margin of spec 041 until spec 045 moved it to PSRAM and added the permanent `recipe` thread's 20 KB, then the `saver` thread's 12 KB (spec 083) and the `impacts` thread's 10 KB (D128); the figure is pessimistic by up to 64 KB, the reserve being partly counted twice, so the room is between 99 and 163 KB, to read on the box); the worst case does not fit, and its small allocations spill into PSRAM (the
fallback above), which has room. Consequences, to read again with the box's own figures (the engine run in
the firmware under QEMU, then on the Dongle Max, "On the box" below):

- the stack, TLS and network figures are estimates: the box's figures ("On the box", below) cover the
  boot and the engine; the network rows stay estimates: the run of spec 023 measured one snapshot with Wi-Fi up ("On the box", below), not the network's cost as a difference of two `heap:` minima; the serial link's rings and the engine thread's stack are the radio image's (spec 021), their figures come from its run on the box (below);
- `SPIRAM_MALLOC_ALWAYSINTERNAL` is 512 bytes since spec 056 (D86): the engine's small blocks over 512 bytes
  are in PSRAM at the price of slower access; 256 is the next step if the internal RAM runs short;
- the internal RAM left after the network is what the firmware's memory line shows at boot.

## The interface

The interface is served from flash and is not copied to RAM; its first-load budget (200 KB gzip
since spec 112, D140) is unchanged by this budget.

## Flash: the radio image's size

The radio image's application, as `esptool elf2image` writes it (the size line of
`sh scripts/validate.sh`, `sh scripts/box.sh flash`), against the slot (5 MB since spec 107, D136; the shares below are of the 4 MB slot they were measured against until spec 106):

| Tree | Application image | Share of the slot |
| ---- | ----------------- | ----------------- |
| Before spec 039 (`main` at the merge of spec 038, built 2026-11-26) | 2,193,632 bytes (2142 KB) | 52 % |
| With spec 039 (2026-11-26) | 2,328,192 bytes (2273 KB) | 55 % |
| With spec 041, the scripts (QuickJS, the shim, `motion-light` under its earlier name; 2026-11-26) | 2,934,192 bytes (2865 KB) | 69 % |
| With spec 041's fixes after the box run (2026-11-26) | 2,964,768 bytes (2895 KB) | 70 % |
| With spec 042 (2026-11-27): the install, update and removal code, the catalogue and the file checks, minus the script's 15 KB of source | 2966 KB | 72 % |
| With spec 046 (2026-11-27): the native `motion-light` recipe's code (its crate, its registration) gone from the radio image, 34 KB smaller | 2932 KB | 71 % |
| Before spec 095 (`main` at the merge of spec 093, 2026-12-02, `opt-level = "s"`, no LTO) | 3447 KB (3,512,336 bytes at `1e9fe9a`, 3430 KB) | 84 % (83 % at `1e9fe9a`) |
| With spec 095 (2026-12-02, before the box run): built for size, 440 KB smaller, `std` with `optimize_for_size` | 3,076,512 bytes (3004 KB) | 73 % |
| `main` at `4525b5d` (2026-12-02, no LTO, with the update and recipe keys) | 3,590,992 bytes (3506 KB) | 85 % |
| With spec 095 on that tree, after the box run (2026-12-02, with the keys): `std` without `optimize_for_size`, 366 KB smaller than `main` | 3,216,176 bytes (3140 KB) | 76 % |
| `main` at spec 100 and the review's fixes of D129 (2026-12-05, built here before spec 102): the specs from 048 to 100 in between (equipment types, energy, users, modes, the dashboard, the recipe room) | 3,593,376 bytes (3509 KB) | 85 %, above the 75 % the size line warns about (the slot still holds it; the warning is a line, not a refusal) |
| With spec 102 (2026-12-05): ESP-IDF's `mdns` managed component (1.8) and `firmware/src/mdns.rs`, **29,888 bytes (29 KB) more**; measured at build; on the box (2026-12-05) the internal RAM's lowest is 70 KB with the setup hotspot, the home network and mDNS together | 3,623,264 bytes (3538 KB) | 86 % |
| With spec 095 on `main` at spec 101 and 102 (2026-12-05, fat LTO, with the keys): `std` without `optimize_for_size`; the merge brought specs 101 and 102 in, so the room left under the 80 % ceiling was **41 KB**; under the 90 % ceiling of D131 (the same day) it is about 450 KB | 3,313,296 bytes (3236 KB) | 79 % (78 % on the size line, rounded down) |
| 0.13.0 (2026-12-06, with the keys): specs 103 and 104 in | 3,379,600 bytes (3300 KB) | 81 % |
| With spec 105 (2026-12-06, `opt-level = "z"`, D134): the code run from flash 2,541,524 bytes, 76 % of the ESP32's 3,342,336-byte window (0.13.0: 2,719,872, 81 %) | 3138 KB on the size line | 76 % |
| With spec 106 (2026-12-06, one sort, D135): the code run from flash 2,469,668 bytes, 74 % of the window | 3067 KB on the size line | 74 % |

The difference, **134,560 bytes (131 KB)**, is the TLS client (ESP-IDF's HTTP client, `esp-tls`, the
client side of mbedTLS), the common certificate bundle (`CONFIG_MBEDTLS_CERTIFICATE_BUNDLE_DEFAULT_CMN`,
the authorities of most of the web in one table in the flash) and the release code of the core and
`fetch.rs`; the split between them is not measured. The bundle is in flash only (a verification
reads it there). With spec 105 the image is under the 90 % ceiling `validate.sh` enforces (D131),
at 76 %, just above the 75 % the size line warns about; the update's slot fits it.

The scripts' share (spec 041, R6.4): the QEMU image's script build (`sim,scripts`) is 2,298,608 bytes against
1,528,656 for the same image without them (`sim`), **769,952 bytes (752 KB)** for QuickJS, `rquickjs`, the shim
and the script, built for size (`opt-level = "s"` then; since spec 105 the Rust side is `"z"`, the C side keeps its flags). The measuring image (1,528,848 bytes) and the box's own image
(530,624 bytes) carry none of it (`scripts/validate.sh` searches their ELF for `JS_NewRuntime`). The radio
image without the scripts was therefore about 2,164,000 bytes (2113 KB) on that tree; with them it was 69 % of
the 4 MB slot of then, under the 75 % the size line warns about.

### What takes the space, and what spec 095 did about it

The linker map of the radio image before spec 095 (`libespidf.map`, the input sections summed by
archive, in KB before the linker merges identical strings, so the shares are approximate and add up to
more than the image: 3,589 against 3,430 KB at `1e9fe9a`):

| Part | KB | Share |
| ---- | -- | ----- |
| The core (`solite-core`, Rust) | about 1,125 | 31 % |
| The firmware's own Rust code (`firmware/src`) | about 480 | 13 % |
| QuickJS and `rquickjs` (script recipes) | about 393 | 11 % |
| Wi-Fi (Espressif's prebuilt libraries) | about 329 | 9 % |
| Rust's `std`, `core`, `alloc`, the backtrace symbolizer, `compiler_builtins` | about 288 | 8 % |
| Other ESP-IDF parts (FreeRTOS, HTTP server, FAT, flash, UART, heap, system) | about 257 | 7 % |
| Other Rust crates (`sha2`, `serde_json`, `esp-idf-svc`, `curve25519-dalek`...) | about 195 | 5 % |
| The embedded interface (gzip) | about 169 | 5 % |
| TLS (mbedTLS, the certificate bundle, `esp-tls`, the HTTP client) | about 159 | 4 % |
| lwIP and the network interface | about 106 | 3 % |
| The C library (newlib, libm) | about 88 | 2 % |

Levers kept, measured on the radio image of `1e9fe9a` (3,512,336 bytes before):

| Lever | Saving |
| ----- | ------ |
| `lto = "fat"`, `codegen-units = 1` (`firmware/Cargo.toml`) | 179,120 bytes |
| `build-std-features = []` (no backtrace symbolizer) and `log`'s `release_max_level_info` (`firmware/.cargo/config.toml`, `firmware/Cargo.toml`) | 217,184 bytes together with `optimize_for_size`, of which 75,104 bytes were `optimize_for_size`'s (measured on the tree of 2026-12-02: 3,141,072 bytes with it, 3,216,176 without), dropped after the box run |
| `CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_SILENT=y` (`firmware/sdkconfig.defaults`) | 48,048 bytes |
| Together | 444,352 bytes (434 KB) |
| `opt-level = "z"` (`firmware/Cargo.toml`, spec 105, D134), after a box timing; measured by the footprint analysis on `main` at `c7af1c9` without the keys (2026-12-06) | 178,028 bytes (174 KB) of code run from flash, 169,920 bytes (166 KB) of image |
| One sort for the program (`crates/core/src/sort.rs`, spec 106, D135) instead of `std`'s per-type copies, and three maps built by insertion | 71,856 bytes (70 KB) of code run from flash, measured on the radio image with the keys (2,541,524 to 2,469,668 bytes) |

Levers measured and rejected: `CONFIG_ESP_ERR_TO_NAME_LOOKUP=n` (7,904 bytes, unreadable error lines),
`CONFIG_ESP_WIFI_ENTERPRISE_SUPPORT=n` (528 bytes), `-Zlocation-detail=none` (34,992 bytes, a panic
without its place), `-Cpanic=immediate-abort` (52,528 bytes, no panic message), `CONFIG_LWIP_IPV6=n`
(24,048 bytes, changes the network), `build-std-features = ["optimize_for_size"]` (75,104 bytes: kept
until the box run of 2026-12-02, dropped for the stack, below). ESP-IDF's size optimisation and its
log level were already in place.

The ceiling: `SIZE_CEILING_PERCENT=90` in `scripts/lib/firmware.sh` (D131), 4,718,592 bytes of the 5 MB slot (spec 107; 3,774,873 bytes of the 4 MB slot before).
`validate.sh` fails, the box session's P5 is KO and `release.sh` refuses to sign above it.

The stacks with fat LTO (D126). Fat LTO inlines a cold helper with large locals into its caller,
whose frame then stays live under everything the caller calls; and `std` built with
`optimize_for_size` gives every stable sort (`sort`, `sort_by_key`, a `BTreeMap` collected from an
iterator, as `serde_json` builds an object) a 4 KB buffer on the stack at every call, even for two
items, which LTO merged into about fifteen callers. On the box (2026-12-02) the dashboard's `GET
/api/v1/dashboard/widgets` then overflowed an HTTP worker's 10 KB (`A stack overflow in task
http-worker`, a restart; the `heap:` line before it read `http stack 0 KB unused of 10 KB`;
`main`'s image, no LTO, read 5 KB unused, engine stack 16 KB unused of 32). The frames, summed
from `entry a1, <n>` in the radio ELF (`objdump -d`), on the worker's path:

| Frame | `main` (no LTO) | Fat LTO, as flashed | Spec 095 now |
| ----- | --------------- | ------------------- | ------------ |
| The worker's loop and `answer` (`start_workers`' closure) | 1936 B | 3136 B (the job threads, the recipe thread's channel and the order wait merged in) | 1488 B |
| `handle_guarded`, `dispatch` | 848 B | 928 B | 928 B |
| `Home::list_widgets` | 96 B | 4176 B (the sort's 4 KB) | 96 B |
| `api::failure`, `Home::list_users`, `ListCursor::devices` | 224, 96, 64 B | 4272, 4240, 4160 B | 224, 224, 80 B |
| `engine::apply_batch` (engine thread) | inlined | 4784 B | 800 B |
| The dashboard's `GET`, by the frames' sum | about 5 KB (the box read 5 KB unused) | about 10.6 KB, over the 10 KB (the box overflowed) | about 4.8 KB |
| Deepest `GET`: a list of more than 20 items (`std`'s `driftsort_main`, 4144 B, out of line) | about 7.6 KB | about 8.7 KB | about 7.3 KB |

The sums take the deepest path the disassembly shows below each handler, the storage's channel and
`serde_json` included, but not the heap's error logging or a panic, and they count a handler's
`POST` branches too: an upper bound, which the box's two readings agree with (`main`'s 5 KB used,
the LTO image's overflow). Spec 095 keeps `std` without `optimize_for_size`
(its stable sort takes the 4 KB buffer only past 20 items, in `driftsort_main`, never inlined),
keeps `job_thread::run`, `run_on_recipe_thread`, `run_on_script_thread` and the order's wait out of
line, and gives each worker 12 KB (4 × 2 KB more of PSRAM): the deepest `GET`, a list of more than
20 items, leaves about 4.9 KB unused by the sum (2.9 KB with 10 KB). The box session checks it:
B7.8 reads every list the interface's pages read, then B7.9 needs at least `HTTP_STACK_MIN_KB` (2)
of `http stack` unused in the next `heap:` line, and no stack overflow in the serial log. Since spec
106 (D135) our code sorts through one sort whose index vectors are in the heap: the deepest `GET`
above no longer carries `driftsort_main`'s 4 KB buffer (the table keeps spec 095's figures).

The engine thread: `engine stack 4984 of 32768 unused` in the QEMU run under a script at QuickJS's
limit with `optimize_for_size` (3292 B on 2026-11-27 without LTO). That figure is the sim path's
only (`script_phase::run`, not `run_metered`); the radio image's `engine stack` under fat LTO is
read on the box (spec 095's merge gate: at least 2 KB unused with a depth script recipe running).

## Not counted

The firmware's own code and constants are in flash. FreeRTOS' kernel objects, the log buffers and
the Wi-Fi driver's static data are inside the "network stack" and "task stacks" rows by their
documented orders of magnitude, not item by item. No script source is in the flash image (spec 042): the installed files are on the data partition (the FAT, at most 4 files of 32 KB and a header), and only a script recipe that is loaded takes PSRAM.

## What QEMU measured (spec 016)

The firmware runs the engine on the simulated radio with the realistic home of D20 and prints
the `engine:` line above. Reading it:

- **Peak 274 KB** (2026-11-27, spec 046: no script is loaded before the `engine:` line, so the home's three instances are stopped; 312 KB at spec 044 with the native recipe running, 311 KB at spec 034; 327 KB after the simulator's memory file is written in a stream, 312 KB at spec 016, 363 KB while the file was built whole in a text of over 32 KB) against the 350 KB ceiling of D27 (D20's 300 KB, above which the first run
  went), 151 KB held when the scenario ends. The largest phase is the second (the recipes'
  start, which starts none now, and the simulator's build, 274 KB), then the load of the home
  (209 KB), the run itself (176 KB) and the radio's identification (167 KB). The peak is an **upper bound** of the engine's: it counts the engine thread's 32 KB stack, the
  simulator and its memory file, the load of the home from its files (the text of
  `devices.json`, 94 KB, and of `equipments.json`, 71 KB, are read whole and parsed: the largest
  transient, about 210 KB with the home, 260 KB before spec 034), and the memory is read as the sum of the low
  watermarks of the internal RAM and the PSRAM, phase by phase (see D26). Both readings, the
  whole run's (329 KB at the first run) and the per-phase one (311 KB), are upper bounds of the
  true peak; the per-phase one is the tighter and never below the true peak. The bound holds for
  what the run exercised: the realistic home, the scenario of `firmware/fixtures/`, no network. It is labelled "QEMU,
  with simulator" and measured on the box with the measuring image ("On the box", below).
- **Internal RAM: 110 KB free at the lowest (95 KB before spec 034, 107 KB at spec 016)**, against the 64 KB floor of `scripts/qemu.sh`. This
  run starts no network: the 70 KB the budget sets for Wi-Fi are not in the figure, and the
  margin that decides is the box's, with the network up ("On the box", below).
- **`SPIRAM_MALLOC_ALWAYSINTERNAL`**: 512 since spec 056 (D86; 4096 before). Spec 034 measured, at 512, in the same run, a peak of 359 KB (sum
  of the whole run's watermarks, against 329 KB at 4096 by the same reading, in the first run) and 149 KB of
  internal RAM at the lowest: more of the engine goes to PSRAM, the total does not shrink. The
  knob moves bytes between the two memories; the way to lower the total is to stream the
  loading of the home.
- **The emulator's flash is slow, and the run does not wait for it.** The engine saves
  `devices.json` (94 KB) once per device when its route is learned (the fixtures carry no route, so
  each device sets one at its first message), about 20 s each in the emulator (far less on the
  box). The 49 saves of the scenario are walked to their end and their
  text dropped (`scenario: 49 saves run without the emulator's flash` in the log); the last save,
  on stop, goes to the flash for real. The simulated radio's own memory stays in RAM once read.
- **The scenario plays at its own pace.** The scenario is held until the radio is identified and
  listening and the loop has turned once; the simulator's clock then counts only the time it
  waits, not the emulator's slow flash writes, so the events come one loop turn after the other.
  The radio drops no callback while it plays (`scripts/qemu.sh` fails if one is logged after
  `scenario: started`), and the `engine:` line counts the devices that got at least one measure
  into the engine (`50 devices (50 reported)`; the script fails when fewer than all did).
  `MAX_QUEUED_CALLBACKS` (16) is a real bound of the radio, but this run does not reach it. The
  engine writes its due files inside the radio loop; on the box a 94 KB write stalls the radio, which
  the emulator no longer shows (the box's stall is in "On the box", below).
- **Orders at the start**: 3 `motion-light` instances of 16 lights each queue 48 orders when they start (the QEMU script phase starts them; on a box, when the recipe is loaded)
  against `orders::queue::MAX_UNATTENDED` (32); the 16 beyond it are logged `recipe order ...
  dropped: the queue of recipe orders is full` and not sent, again when the alarms arrive. The bound holds, and the warning is
  seen at every start of the realistic home (also on the Mac).
- **Orders on the target**: motion sensors 10, 20 and 30 of the realistic home report an alarm
  at 60 s of scenario time; `motion-light` switches the lights, and the orders go through the
  simulated radio, which answers with each light's state.

## Spec 034: shared texts, one-pass read (2026-11-25)

The devices read back from `devices.json` share the catalog's constant texts (`key`, `category`,
`unit`, `valueOn`, `valueOff`) instead of holding a heap copy of each, and `parse_list` builds the
list in one pass. Measured before (`main`, 88fe91b) and after:

| Figure | Before | After |
| ------ | ------ | ----- |
| The 50 devices read back, held (Mac, `devices_load_memory`) | 73938 bytes (72 KB) | 67450 bytes (65 KB) |
| Peak of that read (Mac) | 123106 bytes (120 KB) | 109986 bytes (107 KB) |
| `memory_ceiling`, realistic home (Mac) | 174330 bytes (170 KB); 198180 bytes (193 KB) with 200-byte log entries | unchanged |
| QEMU `engine:` line | heap 176 KB (peak 327 KB); internal 221 KB free (min 95 KB) | heap 159 KB (peak 311 KB); internal 238 KB free (min 110 KB) |
| QEMU, load of the home (phase 1) | 258 KB | 208 KB |

The gain is about 6 KB held on the Mac counter and 17 KB in QEMU (32-bit blocks and headers weigh
more there), taken mostly from the internal RAM, where small blocks go first.

## On the box (spec 020)

Measured on the Dongle Max by `scripts/box.sh`: the box's image for the boot, the measuring image
(feature `flash-saves`: the realistic home with every save written to the flash, timed) for the
engine. The run was made on 2026-11-22 with the box on USB. A save stall above 1 s, or a peak above D27's 350 KB, is written here with its figure
and becomes a line of the roadmap's inbox (or a decision for the ceiling): the limit is never raised.

| Figure | Value | Where it comes from |
| ------ | ----- | ------------------- |
| Free memory at boot, box image | 359 KB internal RAM free (largest block 160 KB), 2045 KB of 2048 KB PSRAM free (2026-11-22) | `sh scripts/box.sh log --image box` (the `memory:` line) |
| Engine, realistic home: heap peak, internal RAM minimum, PSRAM minimum | Heap peak 312 KB (QEMU: 312 KB then, 327 KB on 2026-11-25, 311 KB with spec 034), internal RAM minimum 107 KB free, PSRAM minimum 1916 KB free; 50 devices, 10 zones, 50 equipments, 3 recipes (2026-11-22) | `sh scripts/box.sh log --image sim` (the `engine:` line) |
| FAT partition: size, use after the realistic home | 7964 KB; 208 KB used after the realistic home, kept at the next boot (2026-11-22) | `sh scripts/box.sh log --image sim` (the `storage-after:` line, logged after the last save; `storage:` is the boot value) |
| Save stall: the longest save (file, KB) and the total | Longest save 3770 ms (`devices.json`, 98 KB); 51 saves in 172 s in all; 3945 ms for the one save of a second boot (2026-11-22). Above the 1 s limit: a line of the roadmap inbox | `sh scripts/box.sh log --image sim` (the `saves:` line) |
| Internal RAM with Wi-Fi up | Measured on 2026-11-22, one device known, 10 s after `serving:`: `memory-network: internal 171 KB free (largest block 62 KB), psram 1904 KB free of 2048 KB`. The boot's `memory:` line showed 289 KB internal free, so Wi-Fi, the server and the engine's start took about 118 KB of internal RAM together (a difference of two snapshots, M). Not computed: the network's cost as a difference of two `heap:` minima (234 KB without Wi-Fi, minus a run's first `heap:` internal minimum) and the projection for the realistic home (107 KB minus that cost); until then, the network's cost is the estimate of the table above (70 KB, E) | `sh scripts/box.sh log --image radio` (the `heap:` and `memory-network:` lines) |
| The 33 requests of an equipment with 16 + 16 bindings (the bound of the time; spec 044's 17 requests of 8 + 8 are not measured on the box yet) | Measured on 2026-11-22 over Wi-Fi, the garage's two devices known, a browser tab open on the box: eight runs, never a 503 `Busy`, totals 14.4, 9.0, 10.5, 10.7, 16.1, 19.1, 22.3 and 20.6 s (slowest request 0.8 to 1.1 s); in two runs (9.0 and 10.5 s) one request got no answer (curl status 000), the other 32 answered 201. Over the 10 s limit in seven of the eight: each creation takes 0.15 to 0.65 s against about 0.05 s for a GET (a line of the roadmap inbox) | `sh scripts/measure-api.sh <box address>` |
| The serial link's buffers | 115200 baud, receive ring 4096 B, highest use 262 B, full 0 times, in 4 minutes with one device (2026-11-22) | `sh scripts/box.sh log --image radio` (the `serial:` line, every 240 s) |
| The radio image's internal RAM: minimum free and the engine stack's high-water mark | Boot of the radio image: internal 352 KB free (largest block 160 KB), PSRAM 2046 KB free. After 4 minutes with one device: internal 303 KB free (minimum 234 KB), PSRAM 2020 KB free (minimum 2016 KB), engine stack 27 KB unused of 32 KB. Nothing against D27: the home holds one device (2026-11-22). Since spec 034 the line also prints the largest free block of each memory (the fragmentation's indicator; not yet read on the box) | `sh scripts/box.sh log --image radio` (the `heap:` line) |
| Script recipes on the box (spec 041): internal RAM and the time of a call, one `motion-light` script instance on the garage (the script's earlier name, `motion-light-script`, in that run) | First pass (CPU 160 MHz, flash and PSRAM 40 MHz, before the fixes): `memory-network` 75 KB internal free; after the wave, internal minimum **47 KB**; `scripts:` 12 calls, 24.4 ms on average, 82.7 ms at the most, heap 117 KB. Second pass (the fixes, CPU 240 MHz, flash and PSRAM 80 MHz, D77): `memory-network` 102 KB; after 240 s, minimum 88 KB; after a login, the recipe list, the interface's page and four orders to the light (eight reports into the script), minimum **74 KB**; `scripts:` 15 calls, **13.9 ms** on average, **36.1 ms** at the most, heap 117 KB; PSRAM minimum 1737 KB free (2026-11-26) | `sh scripts/box.sh log --raw` (the `memory-network:`, `heap:` and `scripts:` lines) |

## Spec 044: tighter bounds (2026-11-27)

8 data a device (16 before), 8 data and 8 order bindings an equipment (16 + 16), 20 log lines an
instance (50): the worst case falls by a third and leaves room for the next features.

| Figure | Before | After |
| ------ | ------ | ----- |
| `memory_worst_case`, peak (Mac) | 1,042,032 bytes (1018 KB), with 200-byte log entries | 642,187 bytes (627 KB); 693,067 bytes (676 KB) with 200-byte log entries |
| Logs of the worst case (Mac, as measured) | 86 KB | 31,040 bytes (30 KB) |
| `memory_ceiling`, realistic home (Mac) | 170 KB; 193 KB with 200-byte log entries | 167,699 bytes (164 KB); 177,239 bytes (173 KB) |
| QEMU `engine:` line | heap 159 KB (peak 311 KB); internal 238 KB free (min 110 KB) (spec 034) | heap 161 KB (peak 312 KB); internal 223 KB free (min 96 KB) (the image with QuickJS) |

## Internal RAM with 4 script recipes (spec 056, D86)

The box (0.3.0, threshold 4096, 4 recipes, 1 instance), read on 2026-11-28 from `GET /system/resources`:
85,379 bytes free at rest, **28,348 at the lowest** across installs (largest block 27,648), under the
64 KB floor. The threshold is lowered to 512 and the catalogue held typed (once per read).

| Run (QEMU, sim image with scripts, 50 devices, 3 recipes, one install and one removal) | Threshold 4096 | Threshold 512 |
| --- | --- | --- |
| Free at boot (`memory: internal`) | 347 KB | 347 KB |
| After the engine's load (`engine: internal`) | 233 KB free, min 135 KB | 276 KB free, min 166 KB |
| Lowest during the install (`recipe install: load internal`) | 202,571 / 186,427 B | 255,727 / 237,115 B |
| Lowest after the removal | 205,963 / 170,667 B | 254,371 / 231,955 B |

The box's own figures (installs, updates and removals of 4 recipes) are in spec 056's result.

`schedule-on-off` (20 slots, texts in two languages, 7.9 KB of JSON; `motion-light` has 7 slots, 2.6 KB)
took 94 KB of the internal RAM at its load: the definition read into `serde_json::Value` trees (49 KB),
the `RecipeInfo` built as a second tree (43 KB more), then parsed again when the recipe was
registered (42 KB), every node a block of 512 bytes or less. The definition is now read slot by slot
(`RawValue`), the info is written as JSON text one slot at a time, and the registration and
`GET /recipes` read or serve that text (the id, the name and the equipment slots are read with small
typed structs). QEMU, the install of `schedule-on-off` alone: load step's lowest free internal RAM
258,311 to 164,243 B before (94 KB), 258,311 to 237,579 B after (21 KB). The install step of the QEMU
run now installs both `motion-light` and `schedule-on-off` (internal RAM dip over the whole install,
catalogue and download included: 45 KB and 42 KB) and `validate.sh` refuses a dip over 60 KB.
Every step of a recipe job logs `recipe install: <step> internal <free>/<lowest>` (the lowest since boot on the box; in QEMU the figures are per-phase minima, the run restarting ESP-IDF's local-minimum monitor at each phase).

## Threads started per call (D128, 2026-12-02)

Every Rust thread the firmware starts and joins on ESP-IDF loses 160 to 176 bytes of internal RAM
for good: Rust's thread record (48 bytes) and its parker (a 16-byte pthread mutex and an 84-byte
FreeRTOS semaphore), which ESP-IDF's thread cleanup leaves behind (the cause is in D128). Measured
in QEMU, 100 threads each: 177 bytes a thread for `job_thread::run` (internal or PSRAM stack), 160
for a bare `std::thread` joined, 176 with a name; `ThreadSpawnConfiguration::set` alone loses
nothing.

| Figure | Before (a thread per call) | After (the permanent `impacts` thread) | M / E |
| ------ | -------------------------- | -------------------------------------- | ----- |
| The QEMU check: 200 calls of the impacts' storage (`impacts check:` line), internal RAM free before and after | 352,271 → 317,047 bytes, **35,224 lost** (176 a call) | 340,619 → 340,619 bytes, **0 lost** | M, `sh scripts/qemu.sh` |
| The box at 100 such calls a day (dashboard loads, zone pages, logins, modes turning on) | about 17 KB a day: the 64 KB floor (D23) reached in days to weeks | 0 | E, from the QEMU figure |
| The internal RAM held for it | 10 KB during each call | 10 KB for the whole run (the line of the sum above) | E |

The QEMU run fails when the 200 calls lose more than 512 bytes (`fw_check_impacts_leak`,
`scripts/lib/firmware.sh`). The threads still started per job (`backup`, `update`, `update-pull`,
`update-check`, `safe-home`) run at most about once a day: about 176 bytes each time. The
automatic check, every hour, runs on the permanent `recipe` thread (D133), so it loses none; on a box whose `recipe` thread could not start at boot it runs on an `update-check` thread once a day instead, as before. The automatic check's own stack use on that thread is read on the box (`recipe: thread stack` after an automatic check, spec 104). The `saver` row's 76 KB at the box's lowest
did not count the `impacts` thread's 10 KB, which a call held for its length only: about 66 KB with
it held for good, against the 64 KB floor, to read on the box (`heap:` line) after this change.
