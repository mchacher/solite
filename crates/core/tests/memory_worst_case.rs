//! Worst case of the engine's memory (spec 015 R3, decision D23). One home with every memory bound
//! of the engine at its maximum, under a ceiling of 1 MB. The realistic home (300 KB, D20) is
//! `memory_ceiling.rs`; the two are never added: the box is in one state or the other. The Mac's
//! 64-bit figure is an upper estimate of the ESP32's 32-bit one. This file holds its own counting
//! allocator, so nothing else of the crate's tests may live in it; its two tests take a lock, so
//! that the second never runs while the first measures.
//!
//! Every `pub const MAX_*` of `crates/core/src`, as `file::NAME`, and of `crates/recipe-sdk/src`
//! (spec 041), as `recipe-sdk/src/file::NAME`, and how the test reaches it
//! (`every_memory_bound_is_listed_in_the_header` fails when one is missing from this list):
//!
//! Spec 065 adds no bound: the update events are built only when a client listens, at most about
//! twelve per update, and each client's queue is bounded already (256 events, 8 KB); `GET /health`
//! holds one `Instant`. The 1 MiB ceiling is unchanged.
//!
//! - `recipes/units.rs::MAX_PENDING_WRITES` (not a `pub const`, listed for the same reason): the
//!   runs of a mode's recipe actions waiting for the task, 8, ids only (the actions are read again
//!   from the impacts' file): every mode is turned on below after the task ran the first ones.
//! - `engine/saver.rs::MAX_EARLY_STATE_WRITES_PER_DAY`: a count of the flash's writes, not of
//!   memory: the saver holds it in one counter.
//! - `recipes/mod.rs::MAX_PENDING_SETTLES`: 8 changes of the home waiting for the recipes' task,
//!   a ninth merged into the check of every instance (spec 099).
//! - `devices/registry.rs::MAX_DEVICES`: 64 devices; a 65th is refused at the end.
//! - `devices/registry.rs::MAX_DATA`: 8 data on each device, keys of 32 characters.
//! - `devices/registry.rs::MAX_ORDERS`: 4 orders on each device.
//! - `devices/registry.rs::MAX_NAME_CHARS`: device names of 64 characters.
//! - `radio/coordinator.rs::MAX_OUTPUTS` (spec 093): the outputs of a relay, one order each, so
//!   the registry's `MAX_ORDERS`; asserted equal below. The coordinator's endpoints (8 numbers
//!   per device being paired, 32 devices) are not part of the engine's heap measured here.
//! - `engine/storage.rs::MAX_VALUES_FILE_BYTES` (spec 082): `device-values.json` of the 64 devices
//!   with their 8 data at their values (keys of 32 characters, 13-digit times, the lights' colour
//!   object), written chunk by chunk from `ListCursor::saved_values` like `devices.json`, one chunk
//!   alive at a time and its bytes summed; it must be under this bound, which the load reads it
//!   at. Not in the backup (the archive's files are unchanged).
//! - `zones/mod.rs::MAX_ZONES`: root plus 31 zones through the API; a 33rd is refused.
//! - `zones/mod.rs::MAX_NAME_CHARS`: zone names of 64 characters.
//! - `zones/mod.rs::MAX_ICON_CHARS`: zone icons of 32 characters.
//! - `zones/mod.rs::MAX_DESCRIPTION_CHARS`: zone descriptions of 500 characters.
//! - `modes/mod.rs::MAX_MODES`: 8 modes through the API with the longest name, icon, description and
//!   group (`modes/mod.rs::MAX_GROUP_CHARS`), all active; listed, activated and saved; a 9th is
//!   refused.
//! - `modes/impacts.rs::MAX_IMPACTS`, `modes/impacts.rs::MAX_IMPACT_ACTIONS`,
//!   `modes/impacts.rs::MAX_ACTION_VALUE_BYTES`, `modes/impacts.rs::MAX_IMPACTS_FILE_BYTES`,
//!   `modes/impacts.rs::MAX_IMPACT_BODY_BYTES` (spec 071): the impacts are never held. The test
//!   fills `mode-impacts.json` (on the disk, not in the measured memory) to its cap of 8 KiB
//!   through the API (impacts of 8 order actions first, then small ones, until the 409), then,
//!   with everything above alive, lists the modes (every impact read and served), lists a zone's
//!   impacts, replaces an impact (read, changed, written in chunks), is refused one past the cap,
//!   and turns a mode off and on again so that all of its impacts run (their orders meet the
//!   full queue). What a request reads is dropped with it: the peak is measured over all this.
//! - `dashboard.rs::MAX_WIDGETS`, `dashboard.rs::MAX_WIDGETS_FILE_BYTES`,
//!   `dashboard.rs::MAX_LABEL_CHARS`, `dashboard.rs::MAX_ICON_CHARS`,
//!   `dashboard.rs::MAX_VISIBLE_BINDINGS`, `dashboard.rs::MAX_BINDING_ALIAS_CHARS` (spec 075): the
//!   widgets are never held, as the impacts. The test fills `dashboard-widgets.json` (on the disk,
//!   not in the measured memory) to its cap of 8 KiB through the API (widgets with the longest
//!   label, icon and eight values of 32 characters, until the 409), then, with everything above
//!   alive, lists the widgets (the file read, parsed, sorted and served), creates one more (refused
//!   for the cap), patches one (read, changed, written in chunks, or refused whole), reorders them
//!   all, and deletes one. What a request reads is dropped with it: the peak is measured over all
//!   this.
//! - `equipments/mod.rs::MAX_EQUIPMENTS`: 64 equipments through the API; a 65th is refused.
//! - `equipments/mod.rs::MAX_BINDINGS`: 8 data and 8 order bindings on 32 equipments, from 4
//!   devices each (which hold more, 32 data and 16 orders, so the bound is what cuts); the 8 data
//!   bindings are bound on all 64.
//! - `equipments/mod.rs::MAX_ALIAS_CHARS`: aliases of 32 characters (the device keys), more
//!   distinct ones than the table that shares aliases holds, so none is shared, except the
//!   `temperature` and `humidity` aliases of the 16 devices the history reads (spec 116).
//! - `equipments/extras.rs::MAX_EXTRAS_BYTES`, `equipments/extras.rs::MAX_EXTRAS_TOTAL_BYTES`,
//!   `equipments/extras.rs::MAX_ID_CHARS`: Sowel's optional equipment fields, 64 sets of 128
//!   bytes (8192 in all, a vehicle id of 64 characters and a padded object in each), held beside
//!   the home since the API cannot set an object; the 1024 bytes of one equipment are far under
//!   the total's share, the total is the bound that counts.
//! - `recipes/mod.rs::MAX_INSTANCES`: 16 instances, 2 of the `motion-light` script and 2 of each of
//!   seven copies of it under other ids (8 script recipes, spec 058); a 17th is refused.
//! - `recipes/mod.rs::MAX_PARAMS_BYTES`: params of 2 KB each (nested padding, as
//!   `recipe_params_memory.rs`); the API refuses more, so this is the largest accepted size.
//! - `recipes/mod.rs::MAX_LOG_ENTRIES`: 20 entries in each instance's log, by button presses.
//! - `recipes/mod.rs::MAX_LOG_MESSAGE_BYTES`: the log is measured as it is, then the worst case
//!   (every entry at 200 bytes) is added, as `memory_ceiling.rs` does.
//! - `recipes/kept.rs::MAX_KEPT_FILE_BYTES` (spec 066): `recipe-state.json` holds the state (512
//!   bytes) and the log (20 entries, 200 bytes of message) of 16 instances, at most about 111 KB;
//!   a bigger file is not read. It is read once at the start, before any script runs and any
//!   request is served: the text (at most 128 KB) and its parsed array (the same again, as raw
//!   texts) are freed when the start ends, so it is not added to the peak above; the instances
//!   then hold the same state and log they hold today (`MAX_LOG_ENTRIES`, `MAX_STATE_BYTES`),
//!   plus one `Option<Box<str>>` of at most 512 bytes each until the first start (8 KB in all).
//!   The write is chunked by 4 instances (at most 30 KB at once).
//! - `recipes/mod.rs::MAX_SCRIPT_RECIPES`, `recipes/mod.rs::MAX_INSTANCES_PER_SCRIPT`,
//!   `recipes/script/limits.rs::MAX_SCRIPT_BYTES`, `recipes/script/limits.rs::MAX_INFO_BYTES` (a
//!   recipe's definition, kept once in each of the 8 recipes: the worst case loads each at the bound),
//!   `recipes/script/limits.rs::MAX_TIMERS`, `recipes/script/limits.rs::MAX_HANDLERS`,
//!   `recipes/script/limits.rs::MAX_BOOK_STEP` (the most one book operation grows a book by: the
//!   room asked before it, inside the share, spec 098), `recipes/script/limits.rs::MAX_ALIAS_TOTAL_BYTES` (spec 088: the
//!   book of an instance, kept in Rust beside the runtime, holds at most 16 timers, 32 handlers on aliases
//!   of 512 bytes in all and a state of 512 bytes: 16 instances at every bound are measured at the
//!   end of the test, `books_at_every_bound`, and are charged to their recipes' shares, inside
//!   the scripts' line, not the engine's: the engine keeps no copy of their state, spec 098),
//!   `recipes/script/limits.rs::MAX_LOG_LINES_PER_CALL`,
//!   `recipes/script/limits.rs::MAX_ALIAS_BYTES`, `recipes/script/limits.rs::MAX_END_LINE_BYTES`
//!   (the end of a script's call, checked by the engine: aliases of 64 bytes, log lines of 1600),
//!   `recipes/script/slots.rs::MAX_SLOT_EQUIPMENTS`, `recipes/script/slots.rs::MAX_SLOTS`,
//!   `recipes/script/slots.rs::MAX_TEXT_BYTES` (a `text` slot's value, 64 bytes, kept in the
//!   instance's params, which `MAX_PARAMS_BYTES` already bounds; `motion-light` has no `text` slot)
//!   (spec 041, script recipes): the script engine's one runtime (732 KB on the box, the instances' books inside it, 8 recipes of
//!   at most 224 KB each, spec 058, spec 098) is QuickJS's own memory, which the counting allocator below
//!   does not see (QuickJS allocates through the C library), on its own line of the budget. The
//!   engine's worst case runs 16 instances of eight loaded `motion-light` scripts, 2 in each
//!   (spec 046, D81): it counts their Rust side (slots, listen sets, states, logs), not the
//!   runtime; the scripts' own worst case is the third test of this file
//!   (`scripts_pushed_to_their_limit_in_one_runtime_with_sixteen_instances`), which loads
//!   `MAX_SCRIPT_RECIPES` scripts in one runtime, each with a ballast that takes the runtime to
//!   about 85 % of its limit with the 16 instances. The Mac's limit is twice the box's (64-bit
//!   pointers): the line it prints is the Mac's; the box's 732 KB is checked in QEMU. The bounds are
//!   tested in `script_recipes.rs` and `script_engine.rs`.
//! - `recipes/mod.rs::MAX_CARRIED_EVENTS`: events left for the next turn when scripts ran out of
//!   time (at most 128, the home's own queue bound); empty while no script is slow, as in this
//!   state.
//! - The `motion-light` script's own bounds (`recipes/scripts/motion-light.js`, `validate`, spec
//!   046): 16 lights and 16 buttons in each instance.
//! - `recipe-sdk/src/bounds.rs::MAX_LISTEN_ZONES`, `recipe-sdk/src/bounds.rs::MAX_LISTEN_EQUIPMENTS`,
//!   `recipe-sdk/src/bounds.rs::MAX_LISTEN_DEVICES` (spec 041): the 16 instances' listen sets, each
//!   at 1 zone and 32 equipments (16 lights, 16 buttons) and the motion sources of the zone; the
//!   engine keeps each distinct entry once and 2 bytes per entry in each instance, measured here
//!   in the live bytes.
//! - `recipe-sdk/src/bounds.rs::MAX_STATE_BYTES`: the state text each of the 16 instances keeps
//!   (about 110 bytes with the three keys of `motion-light`), measured in the live bytes.
//! - `recipe-sdk/src/bounds.rs::MAX_ZONE_EQUIPMENT_IDS`,
//!   `recipe-sdk/src/bounds.rs::MAX_VALUE_TEXT_BYTES`, `recipe-sdk/src/bounds.rs::MAX_LOG_LINES_PER_CALL`,
//!   `recipe-sdk/src/bounds.rs::MAX_LOG_LINE_BYTES`: texts that live for one call of a recipe (a view
//!   of an equipment, the ids of a zone, the lines a call logs); the calls of the worst case's
//!   instances are in the peak, each bound is tested in `solite-recipe-sdk`.
//! - `recipe-sdk/src/bounds.rs::MAX_PARAMS_DEPTH`: the nesting of params, checked before they are
//!   parsed a second time; not memory of its own (the params of 2 KB nested as deep as it allows
//!   are what `recipe_params_memory.rs` measures).
//! - `history/mod.rs::MAX_HISTORY_SERIES`, `history/ring.rs::MAX_SERIES`,
//!   `history/ring.rs::MAX_STORED_ALIAS_BYTES`, `history/ring.rs::MAX_RING_READ_BYTES`,
//!   `history/mod.rs::MAX_ANSWER_POINTS`, `history/mod.rs::MAX_RAW_HOURS` (spec 116, D145): the
//!   history of a year. In RAM, inside the home: 32 places of 64 bytes (a hash, a check, the hour
//!   the series started, the 12 five-minute means of the hour in progress; one 2,048-byte
//!   allocation) and the hour that ended and waits for the saver (1,540 bytes): 3,588 bytes, all
//!   32 places taken here by the 16 buttons' `temperature` and `humidity` (a series wanted past 32
//!   is not recorded), the closed hour full. The ring `history.ring` (1,130,496 bytes) is a file of
//!   the disk, written by `populate_ring` (a week of hours, 370 days) and by the saver's pass
//!   (`HistorySaver`: the directory read, the hour loaded, then the hour that ended and the hour in
//!   progress written with the 32 names, then, a day later, the hour that ended and the day closed
//!   from its 24 hour records read back one at a time), both run after the clients, Sowel's seat
//!   and every other bound are alive: what a pass holds (a taken hour 1.5 KB and the hour in
//!   progress 1.5 KB, the write's three sectors 12 KiB after the directory's two copies 8 KiB were
//!   read and dropped; then the day's two sector copies 8 KiB, the sector built 4 KiB and one hour
//!   record 1.7 KB) is alive and counted. The two largest answers
//!   (576 `raw` points and the days of a year, about 27 KB and 24 KB of text) are served as the
//!   host and the box send them, by the ticket's chunks of about 2 KB, none held whole, with the
//!   rest of this test alive; every `ring_read` call is at most `MAX_RING_READ_BYTES` (the file's
//!   `DiskFiles` asserts it). The 16 buttons' devices carry the catalog's short keys for it: the
//!   ballast below pays back what that saves.
//! - `trends/mod.rs::MAX_HEALTH_DAYS`, `trends/mod.rs::MAX_HEALTH_FILE_BYTES`,
//!   `trends/day.rs::MAX_NAMED_RESTARTS` (spec 112): the health over time. The 48 half hours are a
//!   fixed ring inside the home (768 bytes); `health.json` is loaded with 30 days of the longest
//!   rows (4 reasons named and an `other` count each day), so the ring of fixed records is full;
//!   48 samples, one per half hour, fill every point and today; the answer of `GET
//!   /api/v1/system/health` (built as text, no JSON tree) is held over the peak.
//! - `energy/mod.rs::MAX_ENERGY_METERS`, `energy/mod.rs::MAX_ENERGY_FILE_BYTES` (spec 096): the
//!   first device of each of the first `MAX_ENERGY_METERS` groups of four that equipments 32 and
//!   after bind is a meter (`energy` and `energy_total`, as the catalog has them), so 5 equipments
//!   are tracked; each gets a counter report (credited) and the periods are turned (`Home::tick`).
//!   The meters' 5 x 104 bytes are in the peak. `energy.json` is written a meter at a time (a chunk
//!   of about 330 bytes), its bytes summed: they must be under the bound the load reads it at and
//!   under the 4,032 bytes of one sector's write. `computedData` is built for the answers of
//!   `GET /equipments`, streamed and measured below. The engine's figure was 1,048,045 bytes before
//!   this spec. The meters' short keys that the rule forces (alias `energy`, data key
//!   `energy_total`) save bytes the other devices do not; the keys it does not force (the `energy`
//!   data's key, the `energy_total` binding's alias, 5 x 80 bytes) are given back by a 400-byte
//!   ballast, as the `temperature` one does. With the 5 meters and that ballast the figure is
//!   1,048,141 bytes: the margin under the ceiling is 435 bytes (decision D121).
//! - `home/events.rs::MAX_EVENTS`: more reports than the queue holds, not handed over (128 kept).
//! - `home/events.rs::MAX_TEXT_BYTES`: a second queue, held alive, of 128 events whose text is
//!   cut at 32 bytes (no measure carries a text, so the home's own queue never holds one).
//! - `orders/queue.rs::MAX_ORDERS`: 2 orders of the API waiting in the queue.
//! - `orders/queue.rs::MAX_UNATTENDED`: 32 orders of the core waiting, each with the most a recipe
//!   gives: 2 commands (an equipment has one order binding per alias, and a ventilation's `speed`
//!   commands its two relays), an alias of `MAX_ALIAS_CHARS`, the value `ON` (not counted: a mode's
//!   value may be a text padded up to `MAX_ACTION_VALUE_BYTES`). The failed orders whose line is not
//!   in the recipe's log yet, and the orders being sent, take their places in the same 32.
//! - `orders/queue.rs::MAX_WAIT_MS`: a time, no memory.
//! - `orders/zone.rs::MAX_ZONE_ORDER_TARGETS`: 32 targets of a zone order (an id, an alias and a value
//!   each, about 100 bytes), held for the request only, so under the HTTP worker's transient use.
//! - `live/mod.rs::MAX_CLIENTS`: 4 page clients connected; a 5th page is refused.
//! - `live/mod.rs::MAX_QUEUED_EVENTS`: a count of 256 events; the bytes bound below is reached
//!   first (an event is far larger than 32 bytes), so the count is never the limit.
//! - `live/mod.rs::MAX_QUEUED_BYTES`: each page client's queue full, and one batch in flight.
//! - `live/mod.rs::MAX_SOWEL_QUEUED_BYTES`: Sowel's client (its own seat, D129) with its 32 KB
//!   queue full of events the pages do not listen to (nothing shared with them: Sowel picks its
//!   own topics), and one batch in flight.
//! - `api/mod.rs::MAX_JSON_DEPTH`: the nesting of a JSON body, 16 levels; it bounds the parser's
//!   stack, not a collection: nothing is held, the body is refused before any parse
//!   (`json_depth.rs`).
//! - `api/mod.rs::MAX_BODY_BYTES`: one request body of this size held for each of 4 HTTP workers
//!   (the worker count is the host's, 4, as `orders/queue.rs` says).
//! - `radio/measures.rs::MAX_MEASURES_PER_FRAME`: each button press carries 16 measures.
//! - `radio/ash.rs::MAX_PAYLOAD`, `radio/ash.rs::MAX_PENDING`, `radio/ash.rs::MAX_DELIVERED`,
//!   `radio/commands.rs::MAX_COMMANDS`: the radio's queues are not driven here (they need a
//!   transport); their bytes are an estimate by arithmetic, `RADIO_ESTIMATE_BYTES`, added to the
//!   peak.
//! - `radio/ash.rs::MAX_TIMEOUTS`: a count of attempts, no memory.
//! - `radio/serial.rs::MAX_RADIO_RESTARTS`: at most 3 restart times kept (24 bytes), no memory
//!   worth driving here.
//! - `radio/ezsp.rs::MAX_PROTOCOL_VERSION`: a protocol version number, no memory.
//! - `network.rs::MAX_SETTING_BYTES`: the network setting is read from 256 bytes at most; one
//!   short-lived text at boot, far below the rest, not part of the running engine.
//! - `network.rs::MAX_WIFI_BYTES`, `network.rs::MAX_CONSOLE_LINE`: the Wi-Fi settings text (256
//!   bytes) and a console line (512 bytes) are short-lived texts read at boot or from the serial
//!   console, far below the rest, not part of the running engine.
//! - `api/slots.rs::MAX_WORKERS`: the HTTP workers' count, 4, the one `api/mod.rs::MAX_BODY_BYTES`
//!   multiplies.
//! - `live/session.rs::MAX_INCOMING_BYTES`: a client's incoming frame, 1 KB, inside the 2 KB read
//!   buffer counted with `live/mod.rs::MAX_QUEUED_BYTES`.
//! - `settings/mod.rs::MAX_HOME_NAME_CHARS`, `settings/mod.rs::MAX_MANIFEST_URL_CHARS`: the nine
//!   settings at their longest (a name of 64 characters, numbers at the length of their pattern,
//!   a manifest address and a catalogue address of 512 characters), `settings.json` written.
//! - `recipes/install/catalogue.rs::MAX_CATALOGUE_BYTES`, `recipes/install/catalogue.rs::MAX_ENTRIES`,
//!   `recipes/install/catalogue.rs::MAX_ENTRY_URL_CHARS`,
//!   `recipes/install/catalogue.rs::MAX_ENTRY_REPO_CHARS`, `recipes/install/catalogue.rs::MAX_ENTRY_TAGS`,
//!   `recipes/install/catalogue.rs::MAX_ENTRY_TAG_CHARS`,
//!   `recipes/install/catalogue.rs::MAX_ENTRY_NEEDS`, `recipes/install/catalogue.rs::MAX_NEED_ALTERNATIVES`,
//!   `recipes/install/catalogue.rs::MAX_NEED_CHARS` (spec 063: an entry's `needs`, inside the same 32 KB),
//!   `recipes/install/catalogue.rs::MAX_ENTRY_LABEL_CHARS` (spec 059: an entry's `repo`, tags,
//!   `category` and `author`, inside the same 32 KB of the catalogue), `recipes/install/file.rs::MAX_FILE_BYTES`,
//!   `recipes/install/file.rs::MAX_SOURCE_BYTES`, `recipes/install/mod.rs::MAX_REFUSED`,
//!   `recipes/script/load.rs::MAX_INSTALLED_ID_CHARS` (spec 042, installed script recipes): the
//!   catalogue is read whole (32 KB) and held as 32 entries of at most that many bytes; a recipe
//!   job holds the signed file (32 KB) and its source (32 KB) for the length of the job, one job
//!   at a time (`Releases`' mark); the refused files are 8 names and reasons. By arithmetic, not
//!   driven here (`tests/recipe_install.rs` tests each bound): `INSTALL_ESTIMATE_BYTES`, added to
//!   the peak, rounded up to 152 KB (they sit in PSRAM, beside the engine's, and the two scripts'
//!   runtimes on their own line).
//! - `update/release.rs::MAX_MANIFEST_BYTES`, `update/release.rs::MAX_URL_CHARS`,
//!   `update/release.rs::MAX_REDIRECTS` (spec 039): a manifest of 16 KB is held by one check or
//!   pull at a time (one job, `Releases`' mark), beside the cache's one entry of about 2 KB; both
//!   are far under the engine's worst case and counted in `docs/memory-budget.md`, not driven
//!   here (`tests/release.rs` tests each bound); the redirects are a count, not memory.
//! - `update/release.rs::MAX_ETAG_CHARS` (spec 040): the first answer's `ETag` is kept for a
//!   resume, at most 256 characters (a longer one is dropped); 256 bytes for the length of a
//!   pull, no more than the manifest's share, not driven here (`tests/release.rs`).
//! - `auth/mod.rs::MAX_SESSIONS`, `auth/mod.rs::MAX_ATTEMPTS`: 8 sessions of about 80 bytes (spec
//!   076: each carries its account's id and role, and the refresh token it replaced, one per
//!   session) and 10 attempt times of 8 bytes, in RAM only (spec 029); about 750 bytes in all. The test below holds the 8 sessions, with their accounts
//!   (`tests/auth.rs` and `tests/users.rs` test each bound).
//! - `auth/users.rs::MAX_ACCOUNTS`, `auth/users.rs::MAX_USERS_FILE_BYTES` (spec 077, decision
//!   D105): the accounts besides the first are never held, as the impacts and the widgets. The test
//!   fills `users.json` (on the disk, not in the measured memory) to its cap of 4 KiB through the
//!   API (accounts with the longest user name and display name, until the 409 `Too many users`),
//!   changes the first account's password (two hashes), logs in 8 times (the 8 sessions, each with
//!   its account; `lastLoginAt` for each account, about 200 bytes), then, with everything above
//!   alive, lists the accounts (the file read, parsed and served), refreshes a session (the file
//!   read for the answer), changes a display name (read, changed, written), deletes an account and
//!   makes it again (a hash outside the lock), and is refused one past the cap. What a request
//!   reads is dropped with it: the peak is measured over all this.
//! - `auth/mod.rs::MAX_PASSWORD_CHARS`, `auth/mod.rs::MAX_PASSWORD_BYTES`,
//!   `auth/mod.rs::MAX_USERNAME_CHARS`, `auth/mod.rs::MAX_DISPLAY_NAME_CHARS`: the account's
//!   fields, inside a request body (`api/mod.rs::MAX_BODY_BYTES`, counted above); the hash itself
//!   keeps under 1 KB of stack and nothing on the heap that grows.
//! - `auth/sowel.rs::MAX_LINK_NAME_CHARS`, `auth/sowel.rs::MAX_LINK_URL_CHARS` (spec 064): the one
//!   link with Sowel (a name of 64 characters, an address of 128, a 32-byte hash and a date), the
//!   one pairing code of 6 digits and 10 more attempt times of 8 bytes, in RAM; about 500 bytes in
//!   all, far below the rest, so the worst case does not drive them (`tests/sowel_link.rs`).
//! - `auth/mod.rs::MAX_ITERATIONS`: the most iterations a stored hash may declare, a count of
//!   rounds, no memory.
//! - `backup/mod.rs::MAX_ARCHIVE_BYTES`, `backup/mod.rs::MAX_FILE_BYTES`: the worst case's files as
//!   saved (devices, zones, equipments, modes, impacts, widgets, recipes, settings) are summed: each under the file bound,
//!   all under the archive bound. The archive itself is streamed through one 4 KB buffer, never
//!   held (`full_backup_memory.rs` measures 1 MB each way under 32 KB), so it is not built here.
//! - `backup/mod.rs::MAX_FILES`, `backup/mod.rs::MAX_MANIFEST_BYTES`,
//!   `backup/mod.rs::MAX_BACKUP_ITERATIONS`, `backup/mod.rs::MAX_EXPORT_MS`: a count of files (the
//!   fourteen names and at most eight script files, spec 108), the manifest's text (under 8 KB,
//!   on the heap of one HTTP worker, as the update's buffer), a count of rounds and a time limit:
//!   no memory worth driving here.
//! - `backup/mod.rs::MAX_SCRIPT_FILES`, `backup/mod.rs::MAX_NAME_BYTES`,
//!   `backup/mod.rs::MAX_SCRIPT_ID_CHARS`, `backup/mod.rs::MAX_ENERGY_BYTES`,
//!   `backup/mod.rs::MAX_ACCOUNT_BYTES`, `backup/mod.rs::MAX_LINK_BYTES`: counts and per-entry
//!   bounds of the archive (spec 108), each the bound of a file counted elsewhere in this list
//!   (the scripts' 8, the energy file, the users file, the network setting); a restore reads an
//!   entry through the one 4 KB buffer, and the account and link texts it keeps for a check are
//!   at most 4 KiB and 256 bytes.
//! - `update/mod.rs::MAX_UPLOAD_BYTES`: the longest update file an upload may declare; it is
//!   streamed through one 4096-byte buffer, never held (`update_memory.rs` measures a 1 MB
//!   installation under 32 KB), so the worst case does not drive it.
//! - `portal/mod.rs::MAX_NETWORKS`, `portal/mod.rs::MAX_SCAN_RECORDS`,
//!   `portal/mod.rs::MAX_BODY_BYTES` (spec 101): the setup hotspot's list of 20 networks (about 1 KB),
//!   the 40 records one scan reads and the 1 KB body of its join, in the portal's own state, held
//!   only while the hotspot is open: not held by the engine, so the worst case does not drive them
//!   (`tests/portal.rs` tests the bounds).
//! - `supervisor/mod.rs::MAX_KEPT`: six restart times (48 bytes) in the supervisor's record, which
//!   lives in RTC memory (128 bytes in all), not in the heap: nothing to drive here.

mod realistic;
mod worst_case;

use peak_alloc::PeakAlloc;
use serde_json::json;
use solite_core::api::{Reply, handle, handle_stream};
use solite_core::auth::{
    Account, Language, MAX_ACCOUNTS, MAX_SESSIONS, MAX_USERS_FILE_BYTES, PasswordHash,
};
use solite_core::backup::{MAX_ARCHIVE_BYTES, MAX_FILE_BYTES};
use solite_core::dashboard::{
    MAX_BINDING_ALIAS_CHARS, MAX_ICON_CHARS, MAX_LABEL_CHARS, MAX_VISIBLE_BINDINGS, MAX_WIDGETS,
    MAX_WIDGETS_FILE_BYTES,
};
use solite_core::devices::{DeviceWithDetails, Devices, Id, MAX_DEVICES};
use solite_core::energy::{MAX_ENERGY_FILE_BYTES, MAX_ENERGY_METERS};
use solite_core::engine::MAX_VALUES_FILE_BYTES;
use std::sync::Mutex;

use solite_core::engine::HistorySaver;
use solite_core::equipments::{
    Alias, Extras, Field, MAX_ALIAS_CHARS, MAX_BINDINGS, MAX_EXTRAS_BYTES, MAX_EXTRAS_TOTAL_BYTES,
    MAX_ID_CHARS, Piece, RawObject,
};
use solite_core::history::MAX_HISTORY_SERIES;
use solite_core::home::events::{Event, EventQueue, EventValue, MAX_EVENTS, MAX_TEXT_BYTES};
use solite_core::home::{Home, ListCursor};
use solite_core::live::{
    EngineEvent, MAX_CLIENTS, MAX_QUEUED_BYTES, MAX_SOWEL_QUEUED_BYTES, Topic,
};
use solite_core::modes::{MAX_IMPACT_ACTIONS, MAX_IMPACTS, MAX_IMPACTS_FILE_BYTES, MAX_MODES};
use solite_core::orders::{
    DeviceCommand, MAX_ORDERS as MAX_API_ORDERS, MAX_UNATTENDED, OrderRequest, OrderSource,
};
use solite_core::radio::measures::{Measure, Value as MeasureValue};
use solite_core::radio::zcl::Command;
use solite_core::radio::{MeasureEvent, Sender};
use solite_core::recipes::{MAX_INSTANCES, MAX_LOG_ENTRIES};
use solite_core::settings::MAX_HOME_NAME_CHARS;
use solite_core::trends::{MAX_HEALTH_DAYS, MAX_HEALTH_FILE_BYTES};
use solite_core::zones::MAX_ZONES;
use worst_case::{T0, created_id, device, is_meter_device, key, request};

/// The process counts every thread's bytes: this file holds the engine's test alone, so that no
/// other test's thread (its end, its output, its frees) moves the peak; the checks that share its
/// home are in `memory_worst_case_checks.rs`.
#[global_allocator]
static ALLOCATOR: PeakAlloc = PeakAlloc;

/// The ceiling of the engine with every bound at its maximum, decision D23: 1 MiB, raised once
/// by the 32 KB of Sowel's own live seat (its queue, `MAX_SOWEL_QUEUED_BYTES`, D129).
const CEILING_BYTES: usize = 1024 * 1024 + MAX_SOWEL_QUEUED_BYTES;
const MAX_EQUIPMENTS_API: usize = 64;
const DAY_MS: u64 = 86_400_000;
/// HTTP workers of the host, each reading one body at most `api::MAX_BODY_BYTES` long.
const HTTP_WORKERS: usize = 4;
/// The radio's queues, by arithmetic and not measured: about 97 frames of up to 223 bytes (the
/// inbox 64, the callbacks 16, the ASH pending 8 and delivered 8, the one being read) with their
/// 24-byte headers, about 24 KB; the coordinator's records (32 devices in pairing, 64 addresses,
/// 64 activities, 32 answered, 32 ignored) about 15 KB; the commands (8 in flight, 16 results, 16
/// reads, 64 routes) about 5 KB; what the runner adds to the orders being sent (8 records of 300
/// bytes, 8 commands' outcomes) under 3 KB. Rounded up to 48 KB.
const RADIO_ESTIMATE_BYTES: usize = 48 * 1024;
/// The recipe installs (spec 042), by arithmetic: the catalogue's 32 KB body while it is parsed and
/// its 32 entries held (about 48 KB), one job's signed file and source (64 KB), the refused
/// files' names and reasons (under 2 KB). Rounded up to 152 KB (spec 053: 128 KB before the files grew to 32 KB; the sum is 146 KB).
const INSTALL_ESTIMATE_BYTES: usize = 152 * 1024;

fn eui(index: usize) -> [u8; 8] {
    [
        0x00,
        0x12,
        0x4B,
        0x00,
        0x12,
        0x34,
        0x56,
        u8::try_from(index).unwrap_or(0),
    ]
}

/// One request of the plain handler, its status checked; the length of its answer and, for a
/// creation, the id. The answer itself is dropped here, so that the test holds none.
fn exchange(
    home: &mut Home,
    random: &mut dyn FnMut(&mut [u8]) -> Result<(), String>,
    method: &str,
    path: &str,
    body: &str,
    want: u16,
) -> (usize, Option<String>) {
    let answer = handle(home, &request(method, path, body.as_bytes()), T0, random);
    assert_eq!(answer.status, want, "{method} {path}: {answer:?}");
    let created = (answer.status == 201).then(|| created_id(&answer));
    (answer.body.map_or(0, |body| body.len()), created)
}

fn voltage(device: usize, value: f64) -> MeasureEvent {
    MeasureEvent {
        sender: Sender::Eui64(eui(device)),
        endpoint: 1,
        measures: vec![Measure {
            kind: "voltage",
            value: MeasureValue::Number(value),
            unit: "mV",
            device_value: None,
        }],
    }
}

#[test]
fn the_engine_with_every_bound_at_its_maximum_stays_under_its_ceiling() {
    // An output is one order of the registry (spec 093): the two bounds are one.
    assert_eq!(
        solite_core::radio::MAX_OUTPUTS,
        solite_core::devices::MAX_ORDERS
    );
    let mut calls = 0u32;
    let mut random = move |buffer: &mut [u8]| -> Result<(), String> {
        calls += 1;
        buffer.fill(0x5A);
        buffer[..4].copy_from_slice(&calls.to_be_bytes());
        Ok(())
    };
    let base = ALLOCATOR.current_usage();
    ALLOCATOR.reset_peak_usage();

    // Spec 116: the 16 buttons' devices carry the catalog's short keys `temperature` and
    // `humidity` instead of 32 characters (the history records by category, a measure reaches a
    // data by the catalog's key): 1,744 bytes less (measured: the same test with the 32 keys at 32
    // characters read 1,079,204 bytes, with the short ones 1,077,460). This ballast, 1,792 bytes,
    // held to the end, keeps the worst case at least as heavy as it would be with long keys.
    let ballast = vec![0x55u8; 1792];

    // Devices: 64, each with 8 data and 4 orders.
    let mut counter = 0u32;
    let list: Vec<DeviceWithDetails> = (0..MAX_DEVICES).map(|i| device(i, &mut counter)).collect();
    let devices = Devices::from_list(list);
    assert_eq!(devices.list().len(), MAX_DEVICES);
    let device_ids: Vec<String> = devices
        .list()
        .iter()
        .map(|d| d.device.id.to_string())
        .collect();
    let mut home = Home::from_devices(devices, T0);
    // The recipes' task (spec 099): it owns the scripts' runtimes, the home only describes them.
    let clock = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(T0));
    let mut task = realistic::task_for(&home, &clock);

    // Zones: the root and 31 others, with the longest name, icon and description.
    let mut zone_ids = Vec::new();
    for i in 0..MAX_ZONES - 1 {
        let body = json!({
            "name": format!("{:z<64}", format!("Zone {i:02}")),
            "icon": "i".repeat(32),
            "description": "d".repeat(500),
        })
        .to_string();
        let created = handle(
            &mut home,
            &request("POST", "/api/v1/zones", body.as_bytes()),
            T0,
            &mut random,
        );
        assert_eq!(created.status, 201, "{created:?}");
        zone_ids.push(created_id(&created));
    }
    assert_eq!(home.zones().list().len(), MAX_ZONES);

    // Modes: the most, each in a group of its own so that all stay active, with the longest
    // name, icon, description and group.
    for i in 0..MAX_MODES {
        let body = json!({
            "name": format!("{:m<64}", format!("Mode {i}")),
            "icon": "i".repeat(32),
            "description": "d".repeat(500),
            "group": format!("{:g<50}", format!("Group {i}")),
        })
        .to_string();
        let created = handle(
            &mut home,
            &request("POST", "/api/v1/modes", body.as_bytes()),
            T0,
            &mut random,
        );
        assert_eq!(created.status, 201, "{created:?}");
        let path = format!("/api/v1/modes/{}/activate", created_id(&created));
        let on = handle(&mut home, &request("POST", &path, b""), T0, &mut random);
        assert_eq!(on.status, 200, "{on:?}");
    }
    assert_eq!(home.modes().list().len(), MAX_MODES);

    // Equipments: 64. 0 to 15 are the lights (one device each, in the first zone), 16 to 31 the
    // buttons (one device each), 32 to 63 bind four devices each, so 16 order candidates, 8 bound.
    for i in 0..MAX_EQUIPMENTS_API {
        let (kind, zone, devices): (&str, &String, Vec<&String>) = if i < 16 {
            ("light_onoff", &zone_ids[0], vec![&device_ids[i]])
        } else if i < 32 {
            // Buttons of the first zone: the script's slot wants a button of the instance's zone.
            ("button", &zone_ids[0], vec![&device_ids[i]])
        } else {
            let first = 32 + (i - 32) % 8 * 4;
            (
                "sensor",
                &zone_ids[i % 31],
                (first..first + 4).map(|d| &device_ids[d]).collect(),
            )
        };
        let body = json!({
            "name": format!("{:E<64}", format!("Equipment {i:02}")),
            "type": kind,
            "zoneId": zone,
            "deviceIds": devices,
        })
        .to_string();
        let created = handle(
            &mut home,
            &request("POST", "/api/v1/equipments", body.as_bytes()),
            T0,
            &mut random,
        );
        assert_eq!(created.status, 201, "{created:?}");
    }
    assert_eq!(home.equipments().list().len(), MAX_EQUIPMENTS_API);
    assert!(
        home.equipments()
            .list()
            .iter()
            .all(|e| e.data_bindings.len() == MAX_BINDINGS)
    );
    assert!(
        home.equipments().list()[32..]
            .iter()
            .all(|e| e.order_bindings.len() == MAX_BINDINGS)
    );
    let equipment_ids: Vec<String> = home
        .equipments()
        .list()
        .iter()
        .map(|e| e.equipment.id.to_string())
        .collect();
    let lights: Vec<String> = equipment_ids[..16].to_vec();
    let buttons: Vec<String> = equipment_ids[16..32].to_vec();

    // The buttons' `voltage` is rebound as `action`.
    for button in &buttons {
        let (binding, data) = {
            let item = home.equipments().get(button).unwrap();
            let binding = item
                .data_bindings
                .iter()
                .find(|b| b.alias == "voltage")
                .unwrap();
            (binding.id.to_string(), binding.device_data_id.to_string())
        };
        let path = format!("/api/v1/equipments/{button}/data-bindings/{binding}");
        assert_eq!(
            handle(&mut home, &request("DELETE", &path, b""), T0, &mut random).status,
            204
        );
        let path = format!("/api/v1/equipments/{button}/data-bindings");
        let body = format!(r#"{{"deviceDataId":"{data}","alias":"action"}}"#);
        assert_eq!(
            handle(
                &mut home,
                &request("POST", &path, body.as_bytes()),
                T0,
                &mut random
            )
            .status,
            201
        );
    }

    // Spec 117: a choice on every data binding of equipments 28 to 31, the longest name.
    let chosen: Vec<String> = equipment_ids[28..32]
        .iter()
        .flat_map(|id| {
            let item = home.equipments().get(id).unwrap();
            item.data_bindings
                .iter()
                .map(move |b| format!("/api/v1/equipments/{id}/data-bindings/{}", b.id))
        })
        .collect();
    assert_eq!(chosen.len(), 4 * MAX_BINDINGS);
    for path in &chosen {
        let body = r#"{"category":"temperature_outdoor"}"#;
        exchange(&mut home, &mut random, "PATCH", path, body, 204);
    }
    drop(chosen);
    let saved = home.equipments().to_json().unwrap();
    assert_eq!(saved.matches("\"userCategory\"").count(), 4 * MAX_BINDINGS);
    drop(saved);

    // The meters' unforced short keys (the `energy` data's key and the `energy_total` binding's
    // alias could be 32 characters, 5 x (32 + 48) bytes), given back: the worst case is never lighter.
    let energy_ballast = vec![0x55u8; 400];
    // Spec 096: the five meters tracked, each credited by a counter report, the periods turned,
    // and `energy.json` written as the saver does.
    assert_eq!(home.energy().list().len(), MAX_ENERGY_METERS);
    for index in (0..MAX_DEVICES).filter(|i| is_meter_device(*i)) {
        let event = MeasureEvent {
            sender: Sender::Eui64(eui(index)),
            endpoint: 1,
            measures: vec![Measure {
                kind: "energy_total",
                value: MeasureValue::Number(3000.010),
                unit: "kWh",
                device_value: None,
            }],
        };
        home.measures(&event, T0, &mut random).unwrap();
    }
    home.observe_wall(T0 + 1_000);
    home.tick(T0 + 1_000);
    // `energy.json` as the saver writes it, a meter a chunk: its bytes are summed, never held.
    let mut energy_bytes = 0;
    let mut energy_cursor = ListCursor::saved_energy(&home);
    while let Some(chunk) = energy_cursor.next_chunk(&home).unwrap() {
        energy_bytes += chunk.len();
    }
    assert!(
        energy_bytes <= MAX_ENERGY_FILE_BYTES,
        "energy.json of the worst case: {energy_bytes} bytes"
    );
    assert!(energy_bytes < 4_032, "more than one sector: {energy_bytes}");
    println!("memory worst case: energy.json {energy_bytes} bytes for {MAX_ENERGY_METERS} meters");

    // The optional fields of Sowel's equipments (spec 027) at their total bound: 64 equipments of
    // 128 bytes each, 8192 in all, each with a vehicle id of the longest length and an object
    // padded to the size. They are held here beside the home, not in it (the API cannot set an
    // object, a file can), so their heap bytes are counted the same.
    let extras: Vec<Box<Extras>> = (0..MAX_EQUIPMENTS_API)
        .map(|i| {
            let mut extras = Extras::default();
            extras.set(
                Field::UsualVehicleId,
                Some(Piece::Text("v".repeat(MAX_ID_CHARS).into())),
            );
            let pad = |n: usize| RawObject::new(&format!(r#"{{"a":"{}"}}"#, "p".repeat(n)));
            let mut padding = 0;
            loop {
                extras.set(Field::EnergyProfile, pad(padding).map(Piece::Object));
                match extras.json_len().cmp(&128) {
                    std::cmp::Ordering::Less => padding += 1,
                    _ => break,
                }
            }
            assert_eq!(extras.json_len(), 128, "equipment {i}");
            Box::new(extras)
        })
        .collect();
    let extras_json_bytes: usize = extras.iter().map(|e| e.json_len()).sum();
    assert_eq!(extras_json_bytes, MAX_EXTRAS_TOTAL_BYTES);
    assert!(extras.iter().all(|e| e.json_len() <= MAX_EXTRAS_BYTES));

    // Recipes: 16 instances, each with 16 lights, 16 buttons and params padded to 2 KB, in the 8
    // script recipes the engine holds (spec 058), 2 in each: the `motion-light` script and seven
    // copies of it under other ids.
    // The Rust side of the instances is what this counts; QuickJS's own memory is not seen here.
    let recipe_ids = [
        "motion-light",
        "motion-light-b",
        "motion-light-c",
        "motion-light-d",
        "motion-light-e",
        "motion-light-f",
        "motion-light-g",
        "motion-light-h",
    ];
    assert_eq!(recipe_ids.len(), solite_core::recipes::MAX_SCRIPT_RECIPES);
    for id in recipe_ids {
        // Every definition at its bound (`MAX_INFO_BYTES`): a description pads it. Installed, as
        // on the box: the source is not kept (spec 058).
        realistic::install_motion_light_as(
            &mut home,
            task.runners_mut(),
            id,
            solite_core::recipes::script::MAX_INFO_BYTES - 2_800,
        );
    }
    let mut instance_ids = Vec::new();
    for n in 0..MAX_INSTANCES {
        let mut params = json!({
            "zone": zone_ids[0], "lights": lights, "buttons": buttons,
            "timeout": "20s", "maxOnDuration": "5m"
        })
        .to_string();
        params.pop();
        let mut i = 0;
        while params.len() + 20 < 2048 {
            params.push_str(&format!(r#","{i}":{{"a":0}}"#));
            i += 1;
        }
        params.push('}');
        assert!(
            params.len() <= 2048 && params.len() > 2000,
            "{}",
            params.len()
        );
        let recipe_id = recipe_ids[n / (MAX_INSTANCES / recipe_ids.len())];
        let body = format!(r#"{{"recipeId":"{recipe_id}","params":{params}}}"#);
        let created = realistic::answer(
            &mut home,
            &mut task,
            &request("POST", "/api/v1/recipe-instances", body.as_bytes()),
            T0,
            &mut random,
        );
        assert_eq!(created.status, 201, "{created:?}");
        instance_ids.push(created_id(&created));
    }
    // The lights keep their bindings: since spec 024 a light that loses its toggle binding
    // disables the instance (R4), so the long error lines of a missing binding no longer come;
    // the logs fill with the switching lines, and the worst case (every entry at 200 bytes) is
    // added to the peak below.
    // A button is pressed until every log is full; each press is a frame of 16 measures.
    let press = MeasureEvent {
        sender: Sender::Eui64(eui(16)),
        endpoint: 1,
        measures: (0..solite_core::radio::measures::MAX_MEASURES_PER_FRAME)
            .map(|i| Measure {
                kind: if i == 0 { "voltage" } else { "battery" },
                value: MeasureValue::Number(3000.0),
                unit: "mV",
                device_value: None,
            })
            .collect(),
    };
    let mut now = T0;
    for _ in 0..60 {
        now += 1000;
        home.measures(&press, now, &mut random).unwrap();
        home.recompute(now);
        realistic::run_recipes(&mut task, &clock, &mut home, now);
    }
    // Spec 099: the recipes' task is behind and the changes of the home wait for it, at their bound:
    // 8 deletions of equipments named with 64 letters, a ninth merged into the generic check.
    for n in 0..=solite_core::recipes::MAX_PENDING_SETTLES {
        // Names of 64 letters of 2 bytes: the settle keeps 64 bytes of them.
        let name = format!("{n:02}{}", "é".repeat(62));
        home.settle_recipes(
            solite_core::recipes::Settle {
                equipment: Some((Id::from_random([u8::try_from(n).unwrap_or(0); 16]), name)),
                zone: None,
            },
            T0,
        );
    }
    // The queue of events full: more reports than it holds, not handed over.
    for _ in 0..MAX_EVENTS + 2 {
        home.measures(&press, now, &mut random).unwrap();
    }
    assert_eq!(home.events().len(), MAX_EVENTS);

    // The events' text at its bound: a queue held alive, outside the home's own.
    let mut texts = EventQueue::default();
    let long = "t".repeat(MAX_TEXT_BYTES * 4);
    for i in 0..MAX_EVENTS {
        texts.push(Event::Equipment {
            equipment: Id::from_random([u8::try_from(i).unwrap_or(0); 16]),
            alias: Alias::new(&key("event", i, 0)),
            value: EventValue::from_json(&json!(long)),
        });
    }
    assert!(matches!(
        texts.iter().next(),
        Some(Event::Equipment { value: EventValue::Text(t), .. }) if t.len() == MAX_TEXT_BYTES
    ));

    // The queue of orders: the API's and the core's, full, each with the most an order holds: two
    // commands (an alias is bound once in an equipment, so an order has one command, and a
    // ventilation's `speed` two) and an alias of the most characters. The recipe's texts are the ones
    // of its entry in the engine, shared as `NativeHost` shares them.
    let (recipe_name, recipe_id): (std::sync::Arc<str>, std::sync::Arc<str>) =
        ("Motion light".into(), "motion-light".into());
    let order = |equipment: u8| OrderRequest {
        equipment: Id::from_random([equipment; 16]),
        alias: "a".repeat(MAX_ALIAS_CHARS),
        value: json!("ON"),
        source: Some(OrderSource::Recipe {
            instance_id: Id::from_random([2; 16]),
            recipe_name: recipe_name.clone(),
            recipe_id: recipe_id.clone(),
        }),
        commands: (0..2)
            .map(|i| DeviceCommand {
                eui64: eui(i),
                nwk: Some(0x1234),
                endpoint: 1,
                command: Command::On,
            })
            .collect(),
        ordered: None,
    };
    let queue = home.orders();
    // The recipes queued smaller orders of their own: they leave their places.
    while queue.take(T0).is_some() {}
    assert!(queue.is_empty());
    let mut waits = Vec::new();
    for _ in 0..MAX_API_ORDERS {
        waits.push(queue.push_waited(order(1), T0).expect("room"));
    }
    // Each for another equipment: a second one for the same alias would replace the first.
    for n in 0..MAX_UNATTENDED {
        let equipment = u8::try_from(n).expect("a small number") + 10;
        queue
            .push_unattended(order(equipment), T0)
            .expect("a free place");
    }
    assert_eq!(queue.unattended_len(), MAX_UNATTENDED);
    assert!(
        queue.push_waited(order(1), T0).is_err(),
        "a third order of the API"
    );

    // The HTTP workers' bodies, at the largest the core accepts, and the radio's queues.
    let mut bodies: Vec<Vec<u8>> = (0..HTTP_WORKERS)
        .map(|_| vec![b' '; solite_core::api::MAX_BODY_BYTES])
        .collect();
    let radio = vec![0xA5u8; RADIO_ESTIMATE_BYTES];

    // The history (spec 116, D145): its ring is a file of the disk (the 370 days and the 7 days of
    // hours for the 32 places, as `populate_ring` writes them); the saver's pass reads its
    // directory, loads the hour, and later writes the hour that ended (and the one in progress as
    // it is) with the directory's 32 names, closes the day that ended (24 hour records read back,
    // one at a time, merged into the day sector) and tells the home. Its places (the 16 buttons'
    // temperature and humidity: 32 series, all of them), the closed hour and the hour in progress
    // are in the home, counted here; the two largest answers are served at the end of the test.
    let history_dir = std::env::temp_dir().join(format!("solite-impacts-{}", std::process::id()));
    std::fs::create_dir_all(&history_dir).unwrap();
    let history_store = worst_case::DiskFiles(history_dir.clone());
    let today_start = T0 / DAY_MS * DAY_MS;
    worst_case::populate_ring(&history_store, 0x5A17_E001, T0);
    let before_history = ALLOCATOR.current_usage();
    let mut history_saver = HistorySaver::new();
    let mut no_random = |_: &mut [u8]| -> Result<(), String> { Err("none".to_string()) };
    let mut history_pass = |home: &mut Home, now: u64, forced: bool| {
        let locked = Mutex::new(std::mem::replace(home, Home::new(T0)));
        let writes = history_saver.run(&history_store, &locked, now, forced, &mut no_random);
        *home = locked.into_inner().unwrap();
        writes
    };
    history_pass(&mut home, T0 - 380 * DAY_MS, false);
    assert!(home.history_ready(), "the history is ready");
    let reading = |device: usize, value: f64| MeasureEvent {
        sender: Sender::Eui64(eui(device)),
        endpoint: 1,
        measures: ["temperature", "humidity"]
            .map(|kind| Measure {
                kind,
                value: MeasureValue::Number(value),
                unit: "mV",
                device_value: None,
            })
            .to_vec(),
    };
    // The series start a year ago; the last of the day before, then the first of today: the hour
    // 23 closes (the closed hour) and the hour 0 is in progress, every place of both full.
    for wall in [
        T0 - 380 * DAY_MS,
        today_start - 30 * 60_000,
        today_start + 10 * 60_000,
    ] {
        for device in 16..32 {
            home.measures(&reading(device, 20.0 + (wall % 7) as f64), wall, &mut |b| {
                b.fill(0x44);
                Ok(())
            })
            .unwrap();
        }
    }
    assert_eq!(
        home.history().len(),
        MAX_HISTORY_SERIES,
        "the places are full"
    );
    println!(
        "memory worst case, spec 116: the history holds {} bytes in the home (its places, and the hour that ended: counted by the allocator)",
        ALLOCATOR.current_usage() - before_history
    );

    // The health over time (spec 112): 30 days of the longest rows, every half hour measured, the
    // answer held.
    let rows: Vec<serde_json::Value> = (0..MAX_HEALTH_DAYS)
        .map(|d| {
            json!([
                format!("2026-10-{:02}", d + 1),
                65535,
                65535,
                4_294_967_294u32,
                1440,
                [
                    ["safe-mode-retry", 65535],
                    ["workers-stuck", 65535],
                    ["radio-stopped", 65535],
                    ["engine-error", 65535],
                    ["other", 65535]
                ],
                4_294_967_294u32,
                "w",
                -128,
                65535,
                1
            ])
        })
        .collect();
    let health_text = json!({"version": 1, "run": {"boots": 4_294_967_295u32, "clockMs": u64::MAX}, "days": rows}).to_string();
    drop(rows);
    assert!(
        health_text.len() <= MAX_HEALTH_FILE_BYTES,
        "{}",
        health_text.len()
    );
    // The file is the storage's (read, parsed, dropped): the test's copies are not the engine's.
    home.load_health(Some(&health_text));
    drop(health_text);
    assert_eq!(home.health_trends().days().count(), MAX_HEALTH_DAYS);
    for step in 0..48u64 {
        let wall = T0 - 47 * 30 * 60_000 + step * 30 * 60_000;
        home.sample_health(wall, (step + 1) * 60_000, Some(1_000));
    }
    // The answer lives for its request, as every other answer: built at this level, then sent.
    let health_answer = home.health_answer(T0);
    assert!(health_answer.contains("\"today\":true"));
    drop(health_answer);

    // Live clients: the four pages, listening to everything, queues full (a report from a new
    // device away from overflowing), and a batch being written by each: an event taken and held,
    // while the queue fills up again. Sowel's client on its own seat (D129), its 32 KB queue
    // full of mode events the pages do not listen to (nothing shared with them: Sowel picks its
    // own topics), the same event in flight and the queue filled again.
    let hub = home.live();
    let sowel = hub.connect_sowel().expect("Sowel's seat");
    assert!(hub.subscribe(sowel, r#"{"type":"subscribe","topics":["modes"]}"#));
    let mut mode_events = 0usize;
    let mut fill_sowel = || {
        while hub.queued(sowel).1 + 750 <= MAX_SOWEL_QUEUED_BYTES {
            mode_events += 1;
            hub.emit(Topic::Modes, || EngineEvent::ModeActivated {
                mode_id: Id::from_random([u8::try_from(mode_events % 256).unwrap_or(0); 16]),
                mode_name: format!(
                    "Mode {mode_events} of the worst case, a name of sixty-four chars"
                ),
            });
            assert!(mode_events < 512, "Sowel's queue never filled");
        }
    };
    fill_sowel();
    let clients: Vec<_> = (0..MAX_CLIENTS)
        .map(|_| hub.connect().expect("a free slot"))
        .collect();
    assert_eq!(hub.connect(), None, "a fifth page is refused");
    for client in &clients {
        assert!(hub.subscribe(
            *client,
            r#"{"type":"subscribe","topics":["devices","equipments","zones","recipes"]}"#
        ));
    }
    let mut report = 0u32;
    let mut fill_queues = |home: &mut Home| {
        while hub.queued(clients[0]).1 + 750 <= MAX_QUEUED_BYTES {
            report += 1;
            let device = usize::try_from(report).unwrap_or(0) % 32;
            home.measures(
                &voltage(device, 2000.0 + f64::from(report)),
                now,
                &mut |b| {
                    b.fill(0x33);
                    Ok(())
                },
            )
            .unwrap();
            assert!(report < 2000, "the queues never filled");
        }
    };
    fill_queues(&mut home);
    let mut in_flight = Vec::new();
    for client in &clients {
        assert_eq!(hub.close_request(*client), None, "not overflowed");
        let (events, bytes) = hub.queued(*client);
        assert!(bytes + 750 > MAX_QUEUED_BYTES, "full: {bytes} bytes");
        assert_eq!(hub.begin_batch(*client), events);
        in_flight.push(hub.pop(*client).expect("an event to write"));
    }
    fill_queues(&mut home);
    let (queued_events, queued_bytes) = hub.queued(clients[0]);
    assert_eq!(hub.close_request(sowel), None, "Sowel not overflowed");
    let (sowel_events, sowel_bytes) = hub.queued(sowel);
    assert!(
        sowel_bytes + 750 > MAX_SOWEL_QUEUED_BYTES,
        "Sowel's queue is full: {sowel_bytes} bytes"
    );
    assert_eq!(hub.begin_batch(sowel), sowel_events);
    in_flight.push(hub.pop(sowel).expect("an event to write"));
    fill_sowel();
    assert_eq!(hub.close_request(sowel), None, "Sowel not overflowed");
    let (sowel_events, sowel_bytes) = hub.queued(sowel);

    // The logs: `MAX_LOG_ENTRIES` entries each; the worst case (every entry 200 bytes) is added to the peak.
    let mut log_bytes = 0usize;
    for instance in &instance_ids {
        let log = home.recipes().log(instance, MAX_LOG_ENTRIES);
        assert_eq!(log.len(), MAX_LOG_ENTRIES);
        log_bytes += log.iter().map(|e| e.message.len() + 56).sum::<usize>();
    }
    let worst_log_bytes: usize = MAX_INSTANCES * MAX_LOG_ENTRIES * (200 + 56);

    // The long lists are streamed, one chunk alive at a time; the others are whole, one at a
    // time.
    let mut sizes = Vec::new();
    for path in ["/api/v1/equipments", "/api/v1/devices"] {
        let reply = handle_stream(&mut home, &request("GET", path, b""), T0, &mut random);
        let Reply::List(mut cursor) = reply else {
            panic!("{path} is streamed");
        };
        let mut total = 0;
        while let Some(chunk) = cursor.next_chunk(&home).unwrap() {
            total += chunk.len();
        }
        sizes.push(total);
    }
    for path in [
        "/api/v1/zones",
        "/api/v1/zones/aggregation",
        "/api/v1/modes",
    ] {
        let answer = handle(&mut home, &request("GET", path, b""), T0, &mut random);
        assert_eq!(answer.status, 200, "{path}");
    }
    // The save path, chunk by chunk.
    let mut cursors = [
        ListCursor::saved_devices(&home),
        home.take_zones_cursor().expect("zones to write"),
        home.take_equipments_cursor().expect("equipments to write"),
        home.take_modes_cursor().expect("modes to write"),
    ];
    // The readings' file (spec 082), chunk by chunk: its bytes are summed, never held. It is not
    // in the archive, so it is counted apart from `file_bytes`.
    let mut values_bytes = 0;
    let mut values_cursor = ListCursor::saved_values(&home);
    while let Some(chunk) = values_cursor.next_chunk(&home).unwrap() {
        values_bytes += chunk.len();
    }
    assert!(
        values_bytes < MAX_VALUES_FILE_BYTES,
        "device-values.json of the worst case: {values_bytes} bytes"
    );
    println!("memory worst case: device-values.json {values_bytes} bytes");
    // The bytes of each file as saved: the archive of spec 035 must hold them (R9).
    let mut file_bytes: Vec<usize> = Vec::new();
    for cursor in &mut cursors {
        let mut bytes = 0;
        while let Some(chunk) = cursor.next_chunk(&home).unwrap() {
            bytes += chunk.len();
        }
        file_bytes.push(bytes);
    }
    let mut cursor = ListCursor::recipe_instances(&home);
    while cursor.next_chunk(&home).unwrap().is_some() {}
    let mut cursor = home
        .take_recipes_cursor()
        .expect("the recipes are to be written");
    let mut recipes_bytes = 0;
    while let Some(chunk) = cursor.next_chunk(&home).unwrap() {
        recipes_bytes += chunk.len();
    }
    file_bytes.push(recipes_bytes);

    // The settings (spec 026, 039): the eight keys at their longest, `settings.json` written, the sun
    // computed.
    let settings = json!({
        "home.name": "n".repeat(MAX_HOME_NAME_CHARS),
        "home.latitude": "-89.123456789012",
        "home.longitude": "-179.123456789012",
        "home.timezone": "America/Los_Angeles",
        "home.sunriseOffset": "-180",
        "home.sunsetOffset": "-180",
        "update.manifestUrl": format!("https://example.com/{}", "m".repeat(512 - 20)),
        "update.autoCheck": "false",
    })
    .to_string();
    let put = handle(
        &mut home,
        &request("PUT", "/api/v1/settings", settings.as_bytes()),
        T0,
        &mut random,
    );
    assert_eq!(put.status, 200, "{put:?}");
    let mut cursor = home
        .take_settings_cursor()
        .expect("the settings are to be written");
    let mut settings_json = String::new();
    while let Some(chunk) = cursor.next_chunk(&home).unwrap() {
        settings_json.push_str(&chunk);
    }

    // The worst case's files fit the full backup (spec 035, R9): each under `MAX_FILE_BYTES`,
    // all with `settings.json` under `MAX_ARCHIVE_BYTES`.
    file_bytes.push(settings_json.len());
    assert!(
        file_bytes.iter().all(|bytes| *bytes < MAX_FILE_BYTES),
        "a file of the worst case does not fit a backup: {file_bytes:?}"
    );
    assert!(
        file_bytes.iter().sum::<usize>() < MAX_ARCHIVE_BYTES,
        "the worst case's files do not fit a backup: {file_bytes:?}"
    );

    // Spec 071: the modes' impacts, the file at its cap, read and written by requests while
    // everything above is alive. The file is on the disk; only what a request holds is counted.
    let impacts_dir = history_dir.clone();
    home.set_impact_storage(std::sync::Arc::new(worst_case::DiskFiles(
        impacts_dir.clone(),
    )));
    // The saver's history passes (spec 116, D145), with everything above alive (the four pages and
    // Sowel's seat with their queues full, the answers, the settings, the workers' bodies): the
    // first at a stop (`forced`), which takes the hour that ended and the hour in progress and
    // writes them with the directory's 32 names (the call's three sectors, 12 KiB, are alive; the
    // directory's two copies, 8 KiB, were read before them and are dropped); the second a day
    // later, which writes the hour that ended and then closes the day that ended (24 hour records
    // read back one at a time, the day sector's two copies, 8 KiB, and the sector built, 4 KiB).
    // The days before today have their cells in the populated ring: no other day is closed.
    let written = history_pass(&mut home, T0, true);
    assert_eq!(written, 1, "the hours and the directory in one call");
    let written = history_pass(&mut home, today_start + DAY_MS + 5 * 60_000, false);
    assert_eq!(written, 2, "the hour that ended, then the day's close");
    // The history's two largest answers (spec 116, R3), with everything alive: 48 hours of `raw`
    // (up to 577 points) and the days of a year (up to 371), read from the ring on the disk, the
    // plain handler holding the home where the box lets it go; the aliases and the sparkline too.
    let mut history_answers = Vec::new();
    for query in [
        "temperature?aggregation=raw&from=-48h",
        "temperature?aggregation=1d&from=-400d",
        "temperature?aggregation=1h&from=-7d",
    ] {
        let path = format!("/api/v1/history/{}/{query}", buttons[0]);
        // The way the host and the box answer: the ticket's chunks sent one at a time, never put
        // together (the home's lock would be let go here).
        let reply = solite_core::api::handle_stream(
            &mut home,
            &request("GET", &path, b""),
            T0,
            &mut random,
        );
        let solite_core::api::Reply::HistoryRead(ticket) = reply else {
            panic!("{path}: a history ticket");
        };
        let mut stream = ticket.stream();
        let mut bytes = 0;
        while let Some(chunk) = stream.next_chunk() {
            bytes += chunk.len();
        }
        history_answers.push(bytes);
    }
    let sparkline = format!("/api/v1/history/sparkline/{}/humidity", buttons[0]);
    assert_eq!(
        handle(&mut home, &request("GET", &sparkline, b""), T0, &mut random).status,
        200
    );
    let aliases = format!("/api/v1/history/{}", buttons[0]);
    assert_eq!(
        handle(&mut home, &request("GET", &aliases, b""), T0, &mut random).status,
        200
    );
    println!(
        "memory worst case, spec 116: history answers of {history_answers:?} bytes (raw, days, hours)"
    );
    assert!(
        history_answers[0] > 20_000 && history_answers[1] > 20_000,
        "{history_answers:?}"
    );

    let mode_ids: Vec<String> = home
        .modes()
        .list()
        .iter()
        .map(|m| m.id.to_string())
        .collect();
    // The bodies are plain text, as small as the actions they hold: this test's own scaffolding
    // is counted in the peak like anything alive.
    // The three bodies are written into the workers' buffers above (a request's body lives
    // there), so the test adds no copy of its own to what is measured.
    let (big_len, small_len, too_big_len);
    {
        let big = format!(
            r#"{{"actions":[{}]}}"#,
            (0..MAX_IMPACT_ACTIONS)
                .map(|n| format!(
                    r#"{{"type":"order","equipmentId":"{}","orderAlias":"state","value":{}}}"#,
                    lights[0],
                    n % 2 == 0
                ))
                .collect::<Vec<_>>()
                .join(",")
        );
        let small = format!(
            r#"{{"actions":[{{"type":"recipe_toggle","instanceId":"{}","enabled":false}}]}}"#,
            instance_ids[0]
        );
        let too_big = format!(
            r#"{{"actions":[{}]}}"#,
            vec![
                format!(
                    r#"{{"type":"order","equipmentId":"{}","orderAlias":"state","value":"{}"}}"#,
                    lights[0],
                    "v".repeat(250)
                );
                MAX_IMPACT_ACTIONS
            ]
            .join(",")
        );
        for (n, text) in [&big, &small, &too_big].into_iter().enumerate() {
            bodies[n][..text.len()].copy_from_slice(text.as_bytes());
        }
        (big_len, small_len, too_big_len) = (big.len(), small.len(), too_big.len());
    }
    let (big, small, too_big) = (
        &bodies[0][..big_len],
        &bodies[1][..small_len],
        &bodies[2][..too_big_len],
    );
    'fill: for (body, only_first_mode) in [(&big, true), (&small, false)] {
        for (m, mode_id) in mode_ids.iter().enumerate() {
            if only_first_mode && m > 0 {
                break;
            }
            for zone in &zone_ids {
                let path = format!("/api/v1/modes/{mode_id}/impacts/{zone}");
                let answer = handle(&mut home, &request("PUT", &path, body), T0, &mut random);
                match answer.status {
                    200 => {}
                    409 => continue 'fill,
                    other => panic!("an impact: {other} {answer:?}"),
                }
            }
        }
    }
    let impacts_file = std::fs::metadata(impacts_dir.join("mode-impacts.json"))
        .unwrap()
        .len() as usize;
    assert!(
        impacts_file <= MAX_IMPACTS_FILE_BYTES && impacts_file + 2048 > MAX_IMPACTS_FILE_BYTES,
        "the file is at its cap: {impacts_file} bytes"
    );
    file_bytes.push(impacts_file);
    let first_zone = &zone_ids[0];
    for path in [
        "/api/v1/modes".to_string(),
        format!("/api/v1/modes/{}", mode_ids[0]),
        format!("/api/v1/zones/{first_zone}/mode-impacts"),
    ] {
        let answer = handle(&mut home, &request("GET", &path, b""), T0, &mut random);
        assert_eq!(answer.status, 200, "{path}");
        assert!(
            answer.body.as_deref().is_some_and(|b| b.len() > 100),
            "{path}"
        );
    }
    // An impact replaced (read, changed, written), one more than the cap refused, a mode turned
    // off and on: every impact of the first mode runs.
    let path = format!("/api/v1/modes/{}/impacts/{first_zone}", mode_ids[0]);
    let replaced = handle(&mut home, &request("PUT", &path, small), T0, &mut random);
    assert_eq!(replaced.status, 200, "{replaced:?}");
    let path = format!("/api/v1/modes/{}/impacts/{first_zone}", mode_ids[1]);
    let full = handle(&mut home, &request("PUT", &path, too_big), T0, &mut random);
    assert_eq!(full.status, 409, "{full:?}");
    for verb in ["deactivate", "activate"] {
        let path = format!("/api/v1/modes/{}/{verb}", mode_ids[0]);
        let answer = handle(&mut home, &request("POST", &path, b""), T0, &mut random);
        assert_eq!(answer.status, 200, "{verb}: {answer:?}");
    }
    // A mode's actions on instances are the recipes' task's (spec 099): the toggle that stops an
    // instance runs now, as it would a few milliseconds after the request (the events waiting stay
    // where they are, in the home's queue: the test keeps it full).
    realistic::run_waiting(&mut task, &clock, &mut home, T0);
    // Then the task is behind again and the modes' recipe actions wait at their bound
    // (`MAX_PENDING_WRITES`, 8: one run a mode, ids only; the actions stay in the impacts' file and
    // are read again when the task runs them): every mode is turned off and on, and the runs stay.
    for mode_id in &mode_ids {
        for verb in ["deactivate", "activate"] {
            let path = format!("/api/v1/modes/{mode_id}/{verb}");
            let answer = handle(&mut home, &request("POST", &path, b""), T0, &mut random);
            assert_eq!(answer.status, 200, "{verb}: {answer:?}");
        }
    }
    // Only the modes that have impacts queue a run: the file's 8 KB cap leaves them to the first
    // modes. The queue's bound (8 runs of 40 bytes) is a third of a KB.
    assert!(home.recipes().writes_waiting() >= 2);

    // Spec 075: the dashboard's widgets, the file at its cap, read and written by requests while
    // everything above is alive. They go through the same storage handle; the file is on the disk.
    let widget = json!({
        "type": "equipment", "equipmentId": lights[0], "label": "L".repeat(MAX_LABEL_CHARS),
        "icon": "I".repeat(MAX_ICON_CHARS),
        "config": {"visibleBindings": vec!["B".repeat(MAX_BINDING_ALIAS_CHARS); MAX_VISIBLE_BINDINGS]},
    })
    .to_string();
    let mut pinned = Vec::new();
    loop {
        let answer = handle(
            &mut home,
            &request("POST", "/api/v1/dashboard/widgets", widget.as_bytes()),
            T0,
            &mut random,
        );
        match answer.status {
            201 => pinned.push(created_id(&answer)),
            409 => break,
            other => panic!("a widget: {other} {answer:?}"),
        }
    }
    let widgets_file = std::fs::metadata(impacts_dir.join("dashboard-widgets.json"))
        .unwrap()
        .len() as usize;
    assert!(
        widgets_file <= MAX_WIDGETS_FILE_BYTES
            && widgets_file + widget.len() > MAX_WIDGETS_FILE_BYTES
            && pinned.len() <= MAX_WIDGETS,
        "the file is at its cap: {widgets_file} bytes, {} widgets",
        pinned.len()
    );
    file_bytes.push(widgets_file);
    let listed = handle(
        &mut home,
        &request("GET", "/api/v1/dashboard/widgets", b""),
        T0,
        &mut random,
    );
    assert_eq!(listed.status, 200, "{listed:?}");
    assert!(listed.body.as_deref().is_some_and(|b| b.len() > 1000));
    let last = pinned.last().expect("a widget");
    let path = format!("/api/v1/dashboard/widgets/{last}");
    let patched = handle(
        &mut home,
        &request("PATCH", &path, br#"{"label":"Renamed"}"#),
        T0,
        &mut random,
    );
    assert_eq!(patched.status, 200, "{patched:?}");
    let refused = handle(
        &mut home,
        &request("PATCH", &path, widget.as_bytes()),
        T0,
        &mut random,
    );
    assert!(matches!(refused.status, 200 | 409), "{refused:?}");
    let order = json!({ "order": pinned.iter().rev().collect::<Vec<_>>() }).to_string();
    let reordered = handle(
        &mut home,
        &request("PUT", "/api/v1/dashboard/widgets/order", order.as_bytes()),
        T0,
        &mut random,
    );
    assert_eq!(reordered.status, 200, "{reordered:?}");
    let deleted = handle(&mut home, &request("DELETE", &path, b""), T0, &mut random);
    assert_eq!(deleted.status, 204, "{deleted:?}");
    let again = handle(
        &mut home,
        &request("POST", "/api/v1/dashboard/widgets", widget.as_bytes()),
        T0,
        &mut random,
    );
    assert_eq!(again.status, 201, "a place was made: {again:?}");
    let more = handle(
        &mut home,
        &request("POST", "/api/v1/dashboard/widgets", widget.as_bytes()),
        T0,
        &mut random,
    );
    assert_eq!(more.status, 409, "one past the cap: {more:?}");

    // Spec 077: the accounts. The first account is in RAM (its strings and hash); the others are in
    // `users.json`, at its cap, on the disk. Every request below reads and drops the file. What the
    // test itself keeps (the answers, the names) is dropped as soon as it is checked or at the end
    // of the block, so that the figure is the engine's.
    let (users_file, accounts) = {
        home.load_auth(Some(Account {
            id: Id::parse("11111111-1111-4111-8111-111111111111").unwrap(),
            username: "a".repeat(64),
            display_name: "A".repeat(64),
            language: Language::En,
            created_at: T0,
            password: PasswordHash::new("correct horse battery", [7; 16]),
        }));
        let name_of = |n: usize| {
            if n == 0 {
                "a".repeat(64)
            } else {
                format!("{}{n}", "é".repeat(63))
            }
        };
        let password = "correct horse battery";
        let new_password = "another long password";
        let create = |n: usize| {
            json!({
                "username": name_of(n), "password": password, "displayName": "é".repeat(64),
                "role": "standard",
            })
            .to_string()
        };
        // Accounts with the longest names, until the file is full (409 `Too many users`).
        let mut accounts = 1;
        loop {
            let body = create(accounts);
            let answer = handle(
                &mut home,
                &request("POST", "/api/v1/users", body.as_bytes()),
                T0,
                &mut random,
            );
            match answer.status {
                201 => {
                    accounts += 1;
                }
                409 => break,
                other => panic!("an account: {other} {answer:?}"),
            }
        }
        let users_file = std::fs::metadata(impacts_dir.join("users.json"))
            .unwrap()
            .len() as usize;
        assert!(
            users_file <= MAX_USERS_FILE_BYTES
                && users_file + 640 > MAX_USERS_FILE_BYTES
                && accounts <= MAX_ACCOUNTS,
            "the file is at its cap: {users_file} bytes, {accounts} accounts"
        );
        // The first account's password (the current one checked, the new one hashed), then the 8
        // sessions, one login after the other, each account in turn.
        let body = json!({"currentPassword": password, "newPassword": new_password}).to_string();
        exchange(
            &mut home,
            &mut random,
            "PUT",
            "/api/v1/me/password",
            &body,
            200,
        );
        let mut refresh = String::new();
        for turn in 0..MAX_SESSIONS {
            let who = turn % accounts;
            let secret = if who == 0 { new_password } else { password };
            let body = json!({"username": name_of(who), "password": secret}).to_string();
            let answer = handle(
                &mut home,
                &request("POST", "/api/v1/auth/login", body.as_bytes()),
                T0,
                &mut random,
            );
            assert_eq!(answer.status, 200, "login {turn}: {answer:?}");
            if turn == 1 {
                let tokens: serde_json::Value =
                    serde_json::from_str(&answer.body.unwrap()).unwrap();
                refresh = tokens["refreshToken"].as_str().unwrap().to_string();
            }
        }
        // With the 8 sessions alive: the accounts listed (the file read, parsed, served), a session
        // refreshed (the file read for the answer), an account renamed (read, changed, written),
        // deleted and made again (a hash outside the lock), one past the cap refused.
        assert!(exchange(&mut home, &mut random, "GET", "/api/v1/users", "", 200).0 > 1000);
        let body = json!({"refreshToken": refresh}).to_string();
        exchange(
            &mut home,
            &mut random,
            "POST",
            "/api/v1/auth/refresh",
            &body,
            200,
        );
        let listed_ids = home.list_users();
        let path = format!("/api/v1/users/{}", listed_ids[1].id);
        drop(listed_ids);
        exchange(
            &mut home,
            &mut random,
            "PUT",
            &path,
            r#"{"displayName":"Renamed"}"#,
            200,
        );
        exchange(&mut home, &mut random, "DELETE", &path, "", 204);
        exchange(
            &mut home,
            &mut random,
            "POST",
            "/api/v1/users",
            &create(1),
            201,
        );
        let full = json!({
            "username": "é".repeat(64), "password": password, "displayName": "é".repeat(64),
        })
        .to_string();
        exchange(&mut home, &mut random, "POST", "/api/v1/users", &full, 409);
        (users_file, accounts)
    };

    let measured = ALLOCATOR.peak_usage().saturating_sub(base);
    // Counted after the peak is read: the test's own copy of the file is not the engine's.
    let kept = std::fs::read_to_string(impacts_dir.join("mode-impacts.json"))
        .unwrap()
        .matches("\"modeId\"")
        .count();
    assert!(kept > 8 && kept <= MAX_IMPACTS, "{kept} impacts");
    let _ = std::fs::remove_dir_all(&impacts_dir);
    let peak = measured + RADIO_ESTIMATE_BYTES.saturating_sub(radio.len()) + INSTALL_ESTIMATE_BYTES;
    std::hint::black_box(&ballast);
    std::hint::black_box(&energy_ballast);
    let worst = peak + worst_log_bytes.saturating_sub(log_bytes);
    // The scripts' books (handlers, timers, state), Rust heap kept for each instance, are counted
    // on the scripts' line of the budget with the runtime (spec 088, R7, R8), not on the engine's:
    // what the 16 instances above hold of them is taken off here, and the books at every bound
    // are measured at the end of the test.
    let books_here: usize = home.script_stats().iter().map(|(_, s)| s.book).sum();
    let engine_worst = worst.saturating_sub(books_here);

    // One past each collection's bound: refused, and the peak does not grow.
    let before = ALLOCATOR.peak_usage();
    let zone = handle(
        &mut home,
        &request("POST", "/api/v1/zones", br#"{"name":"One too many"}"#),
        T0,
        &mut random,
    );
    assert_eq!(zone.status, 400, "{zone:?}");
    let mode = handle(
        &mut home,
        &request("POST", "/api/v1/modes", br#"{"name":"One too many"}"#),
        T0,
        &mut random,
    );
    assert_eq!(mode.status, 400, "{mode:?}");
    let body = json!({"name": "Too many", "type": "sensor", "zoneId": zone_ids[0]}).to_string();
    let equipment = handle(
        &mut home,
        &request("POST", "/api/v1/equipments", body.as_bytes()),
        T0,
        &mut random,
    );
    assert_eq!(equipment.status, 400, "{equipment:?}");
    let body = json!({
        "recipeId": "motion-light-b",
        "params": {"zone": zone_ids[0], "lights": lights}
    })
    .to_string();
    let recipe = realistic::answer(
        &mut home,
        &mut task,
        &request("POST", "/api/v1/recipe-instances", body.as_bytes()),
        T0,
        &mut random,
    );
    assert_eq!(recipe.status, 400, "{recipe:?}");
    assert_eq!(hub.connect(), None, "a fifth client");
    let notes = home
        .devices
        .identified(
            eui(200),
            Some("Manufacturer"),
            Some("Model"),
            T0,
            &mut random,
        )
        .unwrap();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(home.devices.list().len(), MAX_DEVICES);
    assert_eq!(home.zones().list().len(), MAX_ZONES);
    assert_eq!(home.modes().list().len(), MAX_MODES);
    assert_eq!(home.equipments().list().len(), MAX_EQUIPMENTS_API);
    assert_eq!(
        ALLOCATOR.peak_usage(),
        before,
        "an item past a bound made the peak grow"
    );

    // Everything built above stays alive until here.
    assert_eq!(in_flight.len(), MAX_CLIENTS + 1);
    assert_eq!(waits.len(), MAX_API_ORDERS);
    assert_eq!(bodies.len(), HTTP_WORKERS);
    assert_eq!(texts.len(), MAX_EVENTS);
    assert_eq!(extras.len(), MAX_EQUIPMENTS_API);
    println!(
        "memory worst case, spec 077: users.json {users_file} bytes, {accounts} accounts, {MAX_SESSIONS} sessions"
    );
    println!(
        "memory worst case: measured peak {measured} bytes ({} KB), with the radio's estimate {peak} bytes ({} KB), with every log entry at 200 bytes {worst} bytes ({} KB), of which the optional equipment fields {extras_json_bytes} bytes of JSON; {MAX_CLIENTS} page clients of {queued_events} events and {queued_bytes} bytes, Sowel's of {sowel_events} events and {sowel_bytes} bytes; logs {log_bytes} bytes; GET /equipments {} bytes, GET /devices {} bytes (streamed); settings.json {} bytes; ceiling {CEILING_BYTES}",
        measured / 1024,
        peak / 1024,
        worst / 1024,
        sizes[0],
        sizes[1],
        settings_json.len(),
    );
    assert!(settings_json.len() < 1024, "{settings_json}");
    println!(
        "memory worst case: books of the instances above {books_here} bytes, engine without them {engine_worst} bytes"
    );
    assert!(
        engine_worst < CEILING_BYTES,
        "worst case {engine_worst} bytes (with the books {worst})"
    );
    // The books at every bound, on their own line: the scripts' line counts them.
    println!(
        "memory worst case: the engine without the charged books is {} bytes under {CEILING_BYTES}",
        CEILING_BYTES - engine_worst
    );
    books_at_every_bound();
}

/// The books of 16 instances (8 scripts, 2 each) at every bound of the script API: 32 handlers
/// on aliases of 511 bytes in all, 16 timers, a state of 512 bytes (`book-bounds.js`). They are
/// charged to their recipes' shares, inside the runtime's limit (spec 098, R2): the engine's peak
/// with the 16 filled instances less the same instances with empty books must not grow by more than
/// what the books hold (`Book::heap_bytes`, summed) plus 1 KB: the engine keeps nothing else
/// beside them that grows with them (at spec 088 it kept a copy of each state, 8,188 B).
fn books_at_every_bound() {
    let run = |fill: bool| -> (usize, usize) {
        let mut random = realistic::random();
        let mut built = realistic::build(&mut random);
        for id in built.instance_ids.drain(..) {
            let path = format!("/api/v1/recipe-instances/{id}");
            let gone = realistic::answer(
                &mut built.home,
                &mut built.task,
                &request("DELETE", &path, b""),
                T0,
                &mut random,
            );
            assert_eq!(gone.status, 204);
        }
        // The 8 recipes of the worst case are these: the home's own script goes.
        built
            .home
            .unload_script_recipe(built.task.runners_mut(), "motion-light");
        let base = ALLOCATOR.current_usage();
        ALLOCATOR.reset_peak_usage();
        let source = include_str!("fixtures/scripts/book-bounds.js");
        let clock: solite_core::recipes::ScriptClock = std::sync::Arc::new(|| 0);
        let ids = [
            "book-bounds",
            "book-bounds-b",
            "book-bounds-c",
            "book-bounds-d",
            "book-bounds-e",
            "book-bounds-f",
            "book-bounds-g",
            "book-bounds-h",
        ];
        for id in ids {
            built
                .home
                .load_installed_script_recipe(
                    built.task.runners_mut(),
                    &source.replace("id: \"book-bounds\"", &format!("id: \"{id}\"")),
                    solite_core::update::Version::new(1, 0, 0),
                    std::sync::Arc::new(solite_core::recipes::script::SystemRuntimes),
                    clock.clone(),
                )
                .unwrap();
        }
        for id in ids {
            for _ in 0..MAX_INSTANCES / ids.len() {
                let body = json!({
                    "recipeId": id,
                    "params": {"zone": built.zone_ids[0], "light": built.lights[0], "fill": fill}
                })
                .to_string();
                let created = realistic::answer(
                    &mut built.home,
                    &mut built.task,
                    &request("POST", "/api/v1/recipe-instances", body.as_bytes()),
                    T0,
                    &mut random,
                );
                assert_eq!(created.status, 201, "{created:?}");
            }
        }
        let growth = ALLOCATOR.peak_usage().saturating_sub(base);
        let books = built.home.script_stats().iter().map(|(_, s)| s.book).sum();
        std::hint::black_box(&built);
        (growth, books)
    };
    let (filled_peak, books) = run(true);
    let (empty_peak, empty_books) = run(false);
    // What the engine's peak grows by with the filled books, against what the books are charged
    // (the engine's copies of the fixture's 8 listen entries count too; its listen sets at their
    // bound are on its own line).
    let growth = filled_peak.saturating_sub(empty_peak);
    let charged = books.saturating_sub(empty_books);
    println!(
        "memory worst case: books of 16 instances at every bound: charged growth {charged} bytes, the engine's peak grows by {growth} bytes (with them {filled_peak} bytes, with empty books {empty_peak} bytes; heap_bytes sum {books} bytes, empty {empty_books} bytes)"
    );
    assert!(
        growth + 4096 >= charged,
        "the books hold {charged} bytes more than empty but the peak grew by {growth}"
    );
    assert!(
        growth <= charged + 1024,
        "the engine's peak grows by {growth} bytes with the books full, over the {charged} bytes they are charged plus 1 KB: the engine keeps something besides them"
    );
}
