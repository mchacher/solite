//! Recipes (spec 012): Sowel's `RecipeInstance`, `RecipeLogEntry` and recipe routes, with the
//! recipe engine's two sides (spec 099, D124).
//!
//! `RecipeEngine`, in the home and under its lock, is the bookkeeping: the instances, their logs,
//! the listen sets and the home's interest, the deliveries waiting, the settles waiting, each
//! recipe's description, and per running instance a reader of its state (`StateSource`). It holds
//! no recipe and calls none: the API and the saver read it, and a state is read through its
//! source, so that nothing that reads waits for a call into a recipe.
//!
//! `RecipeRunners` (`runners.rs`) owns the `Recipe` objects, the one QuickJS runtime and the
//! script files' trust, and `RecipeTask` (`task.rs`) is the only thing that calls a recipe: one unit
//! of work at a time, in three phases (plan under the home lock, call with no lock, apply under the
//! lock), the recipe reaching the home through a `LockedHost` that takes the lock for one read or
//! one order. `units.rs` is the engine's half of each unit: what to call (`plan_*`) and what to
//! keep of the answer (`apply_*`). A script recipe can fail as a whole (its runtime is dropped, its
//! instances stop) and comes back by itself within a bound. No I/O and no thread: the host that
//! runs the task gives the clocks, and a recipe's orders go to the home's queue.

pub mod install;
mod kept;
use kept::watched;
pub mod locked_host;
pub mod native;
pub mod runners;
#[cfg(feature = "script-recipes")]
pub mod script;
pub mod task;
pub(crate) mod units;

pub use kept::MAX_KEPT_FILE_BYTES;
/// A log line's level (Sowel's `RecipeLogEntry.level`).
pub use solite_recipe_sdk::Level;
/// Durations as Sowel writes and reads them (moved to the SDK, which recipes share).
pub use solite_recipe_sdk::duration;

use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::value::RawValue;
use solite_recipe_sdk::bounds::MAX_PARAMS_DEPTH;
use solite_recipe_sdk::{
    Event as SdkEvent, EventValue as SdkValue, ListenEntry, Recipe, StateSource,
};

use crate::devices::{Id, iso};
use crate::equipments::Alias;
use crate::failure::{Failure, Outcome};
use crate::home::events::{Event, EventValue, Interest, MAX_EVENTS, cut};
use crate::live::{EngineEvent, LiveHandle, Topic};
use native::RecipeName;

/// Instances kept; one more is refused (400).
pub const MAX_INSTANCES: usize = 16;
/// Log entries kept per instance; the oldest goes first.
pub const MAX_LOG_ENTRIES: usize = 20;
/// A log message is cut at this many bytes.
pub const MAX_LOG_MESSAGE_BYTES: usize = 200;
/// The longest `params`, serialized, in bytes.
pub const MAX_PARAMS_BYTES: usize = 2048;
// Worst case of the bounds: 16 instances x 20 entries x about 260 bytes (200 of message, the rest
// of the entry) is about 83 KB of logs, plus 16 x 2 KB of params kept as text (never parsed
// while kept: 2 KB of nested JSON takes about 112 KB once parsed): about 115 KB. The ceiling test
// measures the params of 16 adversarial instances at about 2.5 KB each. It fits the box's PSRAM
// (2 MB); a home of a few instances holds a few KB.

/// Script recipes loaded at once (spec 041, R3.3, spec 058). Worst case: 8 contexts in one runtime
/// of at most `SHARED_MEMORY_LIMIT` (732 KB), each held to `SCRIPT_MEMORY_LIMIT` (224 KB) by the
/// allocator's count of its share, the instances' books and the heap's block headers included:
/// the scripts' line of the memory budget (spec 111, D139; 784 KB before, since spec 098; 816 KB before that, with the books beside
/// the limit).
pub const MAX_SCRIPT_RECIPES: usize = 8;
/// The memory limit of the engine's one runtime on the box (spec 058, D88): the allocator's
/// (`PsramAllocator` counts the size of each block and refuses past it; QuickJS itself is given no
/// limit there). On the Mac QuickJS's own limit holds, `SYSTEM_SHARED_LIMIT` below. It is the whole
/// scripts' line: 896 KB less `L`, spec 088's measured saving (`G` = 128,320 B) rounded down to
/// 16 bytes, 112 KB (D123, D115's formula); the books of the instances (at their bounds, 16
/// instances: 27,632 B on the Mac, `memory_worst_case.rs`) are inside it, charged to their
/// recipe's share. Spec 111 (D139) lowered it by 52 KB, from 784 KB, to put the PSRAM worst case
/// back above zero (+8 KB, `docs/memory-budget.md`).
pub const SHARED_MEMORY_LIMIT: usize = 732 * 1024;
/// The room a new recipe needs in the runtime to be installed: a script of 32 KB and its
/// instances (spec 053's figures). A recipe is installed when the runtime holds at most its limit
/// less this.
pub const SCRIPT_ADMISSION_ROOM: usize = 160 * 1024;
/// Instances of one script recipe, at most (they share its context, which is bounded: about 10 KB
/// each on the box). A fifth is refused (400); `MAX_INSTANCES` still bounds all recipes together.
pub const MAX_INSTANCES_PER_SCRIPT: usize = 4;
/// A failed script recipe comes back by itself this long after the failure (R3.6).
pub const SCRIPT_RESTART_DELAY_MS: u64 = 60_000;
/// ... at most this many times in a sliding window of `SCRIPT_RESTART_WINDOW_MS` (24 hours); after
/// that, only a person's action brings it back. Worst case: 3 timestamps (24 bytes) per script
/// recipe.
pub const SCRIPT_MAX_AUTO_RESTARTS: usize = 3;
pub const SCRIPT_RESTART_WINDOW_MS: u64 = 24 * 60 * 60 * 1000;
/// After this much time in calls in a row the recipes task pauses one tick (spec 099, R3): a burst
/// of calls leaves the idle task of its core, and a write waiting, their turn. It was the share of
/// a turn of the radio loop before spec 099.
pub const SCRIPT_TURN_LIMIT_MS: u64 = 300;
/// Deliveries waiting for the recipes task, at most. Worst case: 128 events (the home's own queue
/// bound) of about 100 bytes, 13 KB, and only while the recipes are slow; past it the oldest is
/// dropped, counted and logged (`recipeQueue.dropped`).
pub const MAX_CARRIED_EVENTS: usize = MAX_EVENTS;
/// Settles waiting for the recipes task, at most (spec 099, R6): a change past it is merged into
/// the generic check of every instance. Worst case 8 x about 100 bytes (the name cut at 64 bytes); the spec's 16 did not fit the engine's
/// worst case under its 1 MiB ceiling (`memory_worst_case.rs`).
pub const MAX_PENDING_SETTLES: usize = 8;
/// The longest an instance write waits for the recipes task to take it (spec 099, R6), in
/// milliseconds: past it the answer is 503 `Recipes busy` and nothing was done.
pub const RECIPE_WRITE_WAIT_MS: u64 = 5000;

/// Sowel's `RecipeInstance` (`src/shared/types.ts` T:834).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeInstance {
    pub id: Id,
    pub recipe_id: String,
    /// The parameters as the JSON text received (at most `MAX_PARAMS_BYTES`): kept as text, since
    /// parsed JSON takes far more memory; parsed only for a moment (validation, start).
    #[serde(with = "raw_json")]
    pub params: Box<str>,
    pub enabled: bool,
    #[serde(with = "iso")]
    pub created_at: u64,
}

/// `params` as it is written and read: the JSON text itself, never a parsed value.
pub(crate) mod raw_json {
    use serde::de::Error as _;
    use serde::ser::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_json::value::RawValue;

    pub fn serialize<S: Serializer>(text: &str, serializer: S) -> Result<S::Ok, S::Error> {
        let raw: &RawValue = serde_json::from_str(text).map_err(S::Error::custom)?;
        raw.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Box<str>, D::Error> {
        let raw = Box::<RawValue>::deserialize(deserializer).map_err(D::Error::custom)?;
        Ok(raw.get().into())
    }
}

/// Sowel's `RecipeLogEntry`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeLogEntry {
    /// Counts from 1 since the program started.
    pub id: u64,
    pub instance_id: Id,
    #[serde(with = "iso")]
    pub timestamp: u64,
    pub message: Box<str>,
    pub level: Level,
}

/// The params text served as `state` when an instance has no state: no key.
const NO_STATE: &str = "{}";

/// Makes a script recipe's runtime again from its source: a new recipe, or the reason it cannot.
/// Held by the runners (`RecipeRunners`), never by the engine.
pub type Rebuild = Box<dyn FnMut() -> Result<Box<dyn Recipe + Send>, String> + Send>;

/// Where a script recipe comes from (spec 042 R2.3): given by `--recipe-script` (the Mac's
/// developer flag), or installed from a signed file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptSource {
    BuiltIn,
    /// A signed file kept in the data folder, at this version (the header's).
    Installed {
        version: crate::update::Version,
    },
}

/// What a script recipe has that a built-in one has not: where it comes from, whether it runs, and
/// when it comes back. Its runtime and the way to make it again are the runners'.
struct ScriptMeta {
    source: ScriptSource,
    /// The memory limit of its runtime, in bytes (shown by `GET /system/resources`).
    limit: usize,
    /// The `version` the script declares, if any (shown by `GET /system/resources`).
    declared: Option<String>,
    /// `Some` while the recipe failed and its runtime is dropped.
    failed: Option<Failed>,
    /// The monotonic times of the automatic restarts in the last 24 hours, at most
    /// `SCRIPT_MAX_AUTO_RESTARTS`.
    restarts: Vec<u64>,
    /// The instances a restart has not started yet, in creation order, at most `MAX_INSTANCES`;
    /// the recipes task starts them one unit at a time.
    to_start: Vec<Id>,
}

struct Failed {
    since: u64,
    reason: String,
}

/// What `add_script` keeps of where a script came from.
pub(crate) struct ScriptOrigin {
    pub source: ScriptSource,
    /// The definition's text, the one copy.
    pub info: Arc<str>,
    pub limit: usize,
    pub declared: Option<String>,
}

/// A recipe the engine provides, as the home knows it: its description. The recipe itself (the
/// SDK's `Recipe` object, a script's context) is the runners' (`runners.rs`), at the same index.
/// Its id and name are read once from its definition and shared with the orders it sends.
struct Native {
    names: RecipeName,
    /// The definition as JSON text, parsed when asked for: one block, not a tree of small ones
    /// (the box's internal RAM, spec 041).
    info: Arc<str>,
    /// `None` for a recipe linked into the program (the tests' own recipes).
    script: Option<ScriptMeta>,
}

impl Native {
    /// A recipe linked into the program, from its definition text.
    #[cfg(test)]
    fn plain(info: &str) -> Native {
        Native {
            names: Native::names_of_text(info),
            info: Arc::from(info),
            script: None,
        }
    }

    /// The id and the name read from the JSON text, with no tree of the rest.
    fn names_of_text(info: &str) -> RecipeName {
        #[derive(serde::Deserialize, Default)]
        struct Head {
            #[serde(default)]
            id: String,
            #[serde(default)]
            name: String,
        }
        let head: Head = serde_json::from_str(info).unwrap_or_default();
        RecipeName {
            id: Arc::from(head.id),
            name: Arc::from(head.name),
        }
    }

    /// The definition to serve: its own JSON text, written as it is (no tree).
    fn info_ref(&self) -> InfoRef<'_> {
        serde_json::from_str::<&RawValue>(&self.info)
            .map_or(InfoRef::Tree(Value::Null), InfoRef::Text)
    }

    /// The keys of the params that hold equipment ids: read from the JSON text, slot by slot,
    /// with no tree of the definition.
    fn equipment_keys(&self) -> Vec<String> {
        #[derive(serde::Deserialize)]
        struct Slot {
            #[serde(rename = "type", default)]
            kind: Option<String>,
            #[serde(default)]
            id: Option<String>,
        }
        #[derive(serde::Deserialize, Default)]
        struct Head {
            #[serde(default)]
            slots: Vec<Slot>,
        }
        serde_json::from_str::<Head>(&self.info)
            .unwrap_or_default()
            .slots
            .into_iter()
            .filter(|slot| slot.kind.as_deref() == Some("equipment"))
            .filter_map(|slot| slot.id)
            .collect()
    }

    fn is_script(&self) -> bool {
        self.script.is_some()
    }

    /// The reason a failed script recipe failed.
    fn failure(&self) -> Option<&str> {
        self.script
            .as_ref()
            .and_then(|s| s.failed.as_ref())
            .map(|f| f.reason.as_str())
    }
}

/// Who provides a recipe id: its index in the engine's list (built-in recipes first, then the
/// script recipes in the order they were loaded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Provider {
    Native(usize),
}

fn provider_of(natives: &[Native], recipe_id: &str) -> Option<Provider> {
    natives
        .iter()
        .position(|native| &*native.names.id == recipe_id)
        .map(Provider::Native)
}

/// One thing a running instance listens to, in the compact form the home filters with.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Wanted {
    Zone(Id),
    Equipment(Id, Alias),
    Device(Id, Alias),
}

/// The listen sets of the running instances, kept once: instances of one recipe in one zone
/// listen to the same lights, buttons and sensors, so each distinct entry is stored once here and
/// an instance holds the (2-byte) indexes of its entries. At most 1 + 32 + 64 entries per
/// instance, 16 instances, so at most 1552 entries live (about 62 KB when no two instances listen
/// to the same thing, a few KB in a home); entries nobody listens to any more are dropped when the
/// table holds twice what is live (`RecipeEngine::compact_listens`).
#[derive(Debug, Default)]
struct Listens {
    entries: Vec<Wanted>,
}

impl Listens {
    /// The index of an entry, added when it is new.
    fn intern(&mut self, wanted: Wanted) -> Option<u16> {
        let index = match self.entries.iter().position(|e| *e == wanted) {
            Some(index) => index,
            None => {
                self.entries.push(wanted);
                self.entries.len() - 1
            }
        };
        u16::try_from(index).ok()
    }

    /// The indexes of a listen set: an id that is not an id is dropped, each entry once.
    fn indexes(&mut self, listen: &[ListenEntry]) -> Vec<u16> {
        let mut indexes: Vec<u16> = Vec::new();
        for entry in listen {
            let wanted = match entry {
                ListenEntry::Zone { zone } => Id::parse(zone).map(Wanted::Zone),
                ListenEntry::Equipment { equipment, alias } => {
                    Id::parse(equipment).map(|e| Wanted::Equipment(e, Alias::new(alias)))
                }
                ListenEntry::Device { device, key } => {
                    Id::parse(device).map(|d| Wanted::Device(d, Alias::new(key)))
                }
            };
            if let Some(index) = wanted.and_then(|w| self.intern(w))
                && !indexes.contains(&index)
            {
                indexes.push(index);
            }
        }
        indexes.shrink_to_fit();
        indexes
    }
}

/// What the engine keeps of a running instance: which recipe and handle it is, the last listen
/// set a call returned, and a reader of its state. The state is the recipe's (spec 098: the book
/// of a script instance), never copied here; the source reads it without the recipe (spec 099).
struct Running {
    provider: usize,
    handle: u32,
    /// The entries of the last listen set, indexes into the engine's `Listens`.
    listen: Vec<u16>,
    /// Reads the state text; `None` for a recipe that gave no reader.
    source: Option<StateSource>,
}

/// An instance, running or not, with its log.
struct Slot {
    instance: RecipeInstance,
    running: Option<Running>,
    /// At most `MAX_LOG_ENTRIES`, the oldest first.
    log: VecDeque<RecipeLogEntry>,
    /// The state kept across a restart (spec 066), given to the recipe at the instance's next
    /// start and then forgotten. At most `MAX_STATE_BYTES`, a JSON object.
    restored: Option<Box<str>>,
    /// The state or the log changed since `recipe-state.json` was last taken.
    unsaved: bool,
    /// What a start reads back of the state (`kept::watched`), 0 when nothing runs.
    watched: u32,
    /// `watched` changed since the file was last taken: it is written early.
    urgent: bool,
    /// The instance was told the clock is not set, and is to be told when it is.
    waits_clock: bool,
}

/// What an operation of the engine leaves for the runners' side, which the recipes task runs with
/// no lock held, before it plans anything else (the recipes live there). In order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunnerCmd {
    /// The recipe forgets one of its instances.
    Stop { provider: usize, handle: u32 },
    /// The recipe failed as a whole: its runtime is dropped.
    Drop { provider: usize },
    /// The script recipe was taken out: its place goes, the ones after it move up.
    Remove { provider: usize },
}

/// Stops the running instance of a slot, if any: the recipe is told to forget it (a command for the
/// runners' side). True when it ran.
fn stop_running(cmds: &mut Vec<RunnerCmd>, slot: &mut Slot) -> bool {
    let Some(running) = slot.running.take() else {
        return false;
    };
    keep_running(slot, &running);
    cmds.push(RunnerCmd::Stop {
        provider: running.provider,
        handle: running.handle,
    });
    true
}

/// The instance stops while a window of it runs: its state is kept for its next start, which
/// looks for an end missed meanwhile (at most `MAX_STATE_BYTES`, as a restored one). Any other
/// state goes with the instance, and a disable drops this one too (`forget_state`).
fn keep_running(slot: &mut Slot, running: &Running) {
    let state = running.source.as_ref().and_then(|source| source());
    match state {
        Some(state) if kept::says_running(&state) => slot.restored = Some(state.into()),
        _ => forget_watched(slot),
    }
}

/// What a start would act on is gone: the file, which may hold it, is written again early.
fn forget_watched(slot: &mut Slot) {
    if slot.watched != 0 {
        slot.watched = 0;
        slot.unsaved = true;
        slot.urgent = true;
    }
}

/// A disabled instance is out of the game: whoever orders its equipments meanwhile is right, so
/// nothing is left for a later start to act on.
fn forget_state(slot: &mut Slot) {
    slot.unsaved |= slot.restored.take().is_some();
    forget_watched(slot);
}

/// The monotonic clock the script runtimes' time limits and the recipes task's bursts read, in
/// milliseconds (the host's and the firmware's real one; a fake in tests).
pub type ScriptClock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// An event that the instances have not all had: the instances from `resume` on (all of them while
/// `None`) still have to get it. One call into one instance is one delivery.
struct Carried {
    event: Event,
    /// The instance to go on with and its place in the list when it was left: the list
    /// is in creation order, so when the instance was deleted meanwhile, the place it held is where
    /// the instances after it now are.
    resume: Option<(Id, usize)>,
}

/// The figures of the recipes task's queues (`GET /system/resources`, `recipeQueue`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueueFigures {
    /// Deliveries waiting now: the events not yet taken from the home's queue and the ones taken.
    pub waiting: u32,
    /// Events dropped since the boot for want of room (the oldest first).
    pub dropped: u32,
    /// Settles merged into the generic check since the boot.
    pub settles_merged: u32,
}

/// What the runners publish and the engine side reads (`GET /system/resources`, the box's
/// `scripts:` line, the install's admission): per loaded script its counters, and the runtime's
/// totals. Written by the recipes task after each unit, under its own small mutex, never held
/// while the home lock is taken.
#[derive(Debug, Default, Clone)]
pub struct Figures {
    /// The counters of each recipe, at the recipe's place in the engine's list (the runners' list is
    /// the same); the default for one that is failed or keeps none.
    pub scripts: Vec<solite_recipe_sdk::RunStats>,
    /// The runtime's total held and its limit, once a script made it.
    pub runtime: Option<(usize, usize)>,
    /// What the empty context kept first in the runtime takes, in bytes.
    pub anchor: Option<usize>,
}

/// The shared cell of `Figures`.
pub type SharedFigures = Arc<std::sync::Mutex<Figures>>;

/// The instances, at most `MAX_INSTANCES`, in the order they were created.
pub struct RecipeEngine {
    slots: Vec<Slot>,
    next_log_id: u64,
    /// An instance was deleted since `recipe-state.json` was last taken (spec 066).
    removed_unsaved: bool,
    /// Where `recipe.instance.*` events go (spec 013), when the host listens.
    live: Option<LiveHandle>,
    /// The recipes: the built-in ones (a handful, fixed at build time), then the script recipes
    /// loaded (at most `MAX_SCRIPT_RECIPES`), in the order they were loaded.
    natives: Vec<Native>,
    /// Events the instances have not all had (see `Carried`), at most `MAX_CARRIED_EVENTS`.
    carry: VecDeque<Carried>,
    /// What the running instances listen to, each distinct entry once.
    listens: Listens,
    /// The handle the next started instance gets (handles are never reused until they wrap).
    next_handle: u32,
    /// True when what the running instances listen to may have changed since `take_interest_stale`
    /// (an instance started, failed or left a new listen set): the home recomputes its interest.
    interest_stale: bool,
    /// What the runners' side must do next (see `RunnerCmd`), at most a few per operation.
    cmds: Vec<RunnerCmd>,
    /// The settles waiting for the task, at most `MAX_PENDING_SETTLES`, a change equal to one
    /// waiting is not queued twice. Small entries, room made for all of them at the first one.
    settles: VecDeque<Pending>,
    /// A change came when the settles were full: the generic check of every instance is due.
    settle_all: bool,
    /// Settles merged into the generic check since the boot; saturating.
    settles_merged: u32,
    /// Deliveries dropped from the carried queue since the boot; saturating.
    dropped: u32,
    /// Mode runs (a mode's recipe actions) waiting for the task, at most `MAX_PENDING_WRITES`.
    writes: VecDeque<units::PendingRun>,
    /// What the runners publish (see `Figures`).
    figures: SharedFigures,
    /// Where an installed script's file is read again and the key that checks it (spec 058): the
    /// home sets them, the runners read them.
    #[cfg(feature = "script-recipes")]
    script_trust: script::SharedTrust,
}

impl Default for RecipeEngine {
    fn default() -> Self {
        RecipeEngine::new()
    }
}

/// Builds and sends a `recipes` event, only if a client listens to that topic.
fn announce(live: &Option<LiveHandle>, build: impl FnOnce() -> EngineEvent) {
    if let Some(live) = live {
        live.emit(Topic::Recipes, build);
    }
}

impl std::fmt::Debug for RecipeEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecipeEngine")
            .field("instances", &self.slots.len())
            .finish()
    }
}

/// Counts the bytes written to it and keeps none.
struct Counter(usize);

impl Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

const NO_CLOCK_LINE: &str = "The clock is not set: times of day wait for it";
const CLOCK_LINE: &str = "The clock is set: times of day are followed again";

/// Whether a setting of the params is a time of day ("HH:MM", as the `time` slots hold).
fn names_a_time(params: &str) -> bool {
    serde_json::from_str::<serde_json::Map<String, Value>>(params).is_ok_and(|params| {
        params.values().filter_map(Value::as_str).any(|text| {
            let bytes = text.as_bytes();
            bytes.len() == 5
                && bytes[2] == b':'
                && [0, 1, 3, 4].iter().all(|i| bytes[*i].is_ascii_digit())
        })
    })
}

/// The parameters serialized, kept as text; `None` when they are over `MAX_PARAMS_BYTES`. The
/// size is counted first, so that nothing large is ever built.
pub(crate) fn params_text(params: &Value) -> Option<Box<str>> {
    let mut counter = Counter(0);
    if serde_json::to_writer(&mut counter, params).is_err() || counter.0 > MAX_PARAMS_BYTES {
        return None;
    }
    serde_json::to_string(params)
        .ok()
        .map(String::into_boxed_str)
}

/// How deep `value` nests: a scalar is 0, an object or a list is 1 plus its deepest member (the
/// params object itself is the first level). It stops looking `limit` levels down: the answer is
/// at most `limit + 1`, so that nothing deeper is ever walked.
fn depth(value: &Value, limit: usize) -> usize {
    let members: Box<dyn Iterator<Item = &Value> + '_> = match value {
        Value::Array(list) => Box::new(list.iter()),
        Value::Object(fields) => Box::new(fields.values()),
        _ => return 0,
    };
    if limit == 0 {
        return 1;
    }
    1 + members.map(|v| depth(v, limit - 1)).max().unwrap_or(0)
}

/// 400 `Invalid params: params nested too deeply` for params nested over `MAX_PARAMS_DEPTH`
/// levels: checked by the engine before any recipe sees them, so that no recipe (built in or
/// script) ever parses params deeper than that.
pub(crate) fn check_depth(params: &Value) -> Result<(), Failure> {
    if depth(params, MAX_PARAMS_DEPTH) > MAX_PARAMS_DEPTH {
        return Err(Failure::new(
            400,
            "Invalid params: params nested too deeply",
        ));
    }
    Ok(())
}

fn not_found() -> Failure {
    Failure::new(404, "Instance not found")
}

/// A change of the home that a settle looks at (spec 024, R4): the equipment deleted (its id and
/// name), the zone deleted. Both `None` for a change that only can make settings invalid (an
/// equipment changed, a binding or a device removed).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settle {
    pub equipment: Option<(Id, String)>,
    pub zone: Option<Id>,
}

/// A change waiting for its settle, as small as it can be: an equipment's id and its name cut at
/// 64 bytes, or a zone's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pending {
    Equipment(Id, Box<str>),
    Zone(Id),
}

/// A recipe's definition as it is served: its own JSON text, or a tree.
pub enum InfoRef<'a> {
    Text(&'a RawValue),
    Tree(Value),
}

impl serde::Serialize for InfoRef<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            InfoRef::Text(text) => text.serialize(serializer),
            InfoRef::Tree(tree) => tree.serialize(serializer),
        }
    }
}

/// Takes the id `gone` out of the given keys of `params` (removed from a list, a single id
/// becomes `""`), and says which keys named it; none when nothing did (or `params` is not an
/// object).
fn prune_equipment(params: &mut Value, keys: &[String], gone: &str) -> Vec<String> {
    let Some(fields) = params.as_object_mut() else {
        return Vec::new();
    };
    let mut pruned = Vec::new();
    for key in keys {
        match fields.get_mut(key.as_str()) {
            Some(Value::Array(list)) => {
                let before = list.len();
                list.retain(|v| v.as_str() != Some(gone));
                if list.len() != before {
                    pruned.push(key.clone());
                }
            }
            Some(slot @ Value::String(_)) if slot.as_str() == Some(gone) => {
                *slot = Value::String(String::new());
                pruned.push(key.clone());
            }
            _ => {}
        }
    }
    pruned
}

/// A core event as a recipe gets it: ids as canonical texts.
fn sdk_event(event: &Event) -> SdkEvent {
    let value = |value: &EventValue| match value {
        EventValue::Null => SdkValue::Null,
        EventValue::Bool(b) => SdkValue::Bool(*b),
        EventValue::Number(n) => SdkValue::Number(*n),
        EventValue::Text(text) => SdkValue::Text(text.to_string()),
    };
    match event {
        Event::Zone {
            zone,
            motion,
            luminosity,
        } => SdkEvent::Zone {
            zone: zone.to_string(),
            motion: *motion,
            luminosity: *luminosity,
        },
        Event::Equipment {
            equipment,
            alias,
            value: v,
        } => SdkEvent::Equipment {
            equipment: equipment.to_string(),
            alias: alias.to_string(),
            value: value(v),
        },
        Event::Device {
            device,
            key,
            value: v,
            was_active,
        } => SdkEvent::Device {
            device: device.to_string(),
            key: key.to_string(),
            value: value(v),
            was_active: *was_active,
        },
    }
}

impl RecipeEngine {
    /// An engine with no instance and no recipe: no recipe is built in (spec 046). The scripts
    /// come from the catalogue, a file or `--recipe-script`.
    pub fn new() -> Self {
        RecipeEngine {
            slots: Vec::new(),
            next_log_id: 0,
            removed_unsaved: false,
            live: None,
            natives: Vec::new(),
            carry: VecDeque::new(),
            listens: Listens::default(),
            next_handle: 0,
            interest_stale: false,
            cmds: Vec::new(),
            settles: VecDeque::new(),
            settle_all: false,
            settles_merged: 0,
            dropped: 0,
            writes: VecDeque::new(),
            figures: SharedFigures::default(),
            #[cfg(feature = "script-recipes")]
            script_trust: Default::default(),
        }
    }

    /// The cell of the script trust, which the runners share.
    #[cfg(feature = "script-recipes")]
    pub(crate) fn script_trust_cell(&self) -> script::SharedTrust {
        Arc::clone(&self.script_trust)
    }

    /// The cell the runners publish their figures in (`RecipeRunners::new` takes a clone).
    pub fn figures_cell(&self) -> SharedFigures {
        Arc::clone(&self.figures)
    }

    /// A copy of the published figures.
    pub(crate) fn figures(&self) -> Figures {
        self.figures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// True once when the running instances or their listen sets changed since last asked.
    pub(crate) fn take_interest_stale(&mut self) -> bool {
        std::mem::take(&mut self.interest_stale)
    }

    /// Where the engine sends its `recipe.instance.*` events.
    pub fn set_live(&mut self, live: LiveHandle) {
        self.live = Some(live);
    }

    // ---- The registry ----

    /// Who provides a recipe id; `None` for a recipe nobody provides.
    fn provider(&self, recipe_id: &str) -> Option<Provider> {
        provider_of(&self.natives, recipe_id)
    }

    /// The counters of each loaded script recipe that runs, in load order (spec 041 R6.3): its
    /// id and `solite_recipe_sdk::RunStats`, as the task last published them. A script recipe that
    /// is failed has none.
    pub fn script_stats(&self) -> Vec<(String, solite_recipe_sdk::RunStats)> {
        let figures = self.figures();
        self.natives
            .iter()
            .enumerate()
            .filter(|(_, native)| native.is_script())
            .filter_map(|(index, native)| {
                let stats = figures.scripts.get(index).copied()?;
                if stats == solite_recipe_sdk::RunStats::default() {
                    return None;
                }
                Some((native.names.id.to_string(), stats))
            })
            .collect()
    }

    /// Every recipe's definition, to serve as it is.
    pub fn recipe_infos(&self) -> Vec<InfoRef<'_>> {
        self.natives.iter().map(Native::info_ref).collect()
    }

    /// One recipe's definition, `None` for a recipe that does not exist.
    pub fn recipe_info(&self, id: &str) -> Option<InfoRef<'_>> {
        match self.provider(id)? {
            Provider::Native(index) => Some(self.natives[index].info_ref()),
        }
    }

    /// One recipe's definition as JSON text (the answer of an install or an update adds its
    /// `version`).
    pub fn recipe_info_text(&self, id: &str) -> Option<String> {
        match self.provider(id)? {
            Provider::Native(index) => Some(self.natives[index].info.to_string()),
        }
    }

    // ---- Reading ----

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The instances, oldest first.
    pub fn instances(&self) -> impl Iterator<Item = &RecipeInstance> {
        self.slots.iter().map(|s| &s.instance)
    }

    pub fn get(&self, id: &Id) -> Option<&RecipeInstance> {
        self.slots
            .iter()
            .find(|s| s.instance.id == *id)
            .map(|s| &s.instance)
    }

    /// True while the instance runs (enabled, and started without failure).
    pub fn is_running(&self, id: &Id) -> bool {
        self.slots
            .iter()
            .any(|s| s.instance.id == *id && s.running.is_some())
    }

    /// The state of an instance, the JSON object its recipe wrote (`{}` when it has no key or
    /// does not run, one restored at boot and not started included); `None` for an unknown id. The
    /// engine keeps no copy of it (spec 098): a running instance's source is read (spec 099: no
    /// call into the recipe, so it never waits for one), an owned text.
    pub fn state_of(&self, id: &Id) -> Option<String> {
        self.slots.iter().find(|s| s.instance.id == *id).map(|s| {
            s.running
                .as_ref()
                .and_then(|running| running.source.as_ref())
                .and_then(|source| source())
                .unwrap_or_else(|| NO_STATE.to_string())
        })
    }

    /// The last `limit` entries of an instance's log, newest first; none for an unknown id.
    pub fn log(&self, id: &str, limit: usize) -> Vec<&RecipeLogEntry> {
        let Some(id) = Id::parse(id) else {
            return Vec::new();
        };
        self.slots
            .iter()
            .find(|s| s.instance.id == id)
            .map(|s| s.log.iter().rev().take(limit).collect())
            .unwrap_or_default()
    }

    /// What the running instances listen to, from the listen sets their last calls returned.
    pub fn interest(&self) -> Interest {
        let mut interest = Interest::new();
        for running in self.slots.iter().filter_map(|s| s.running.as_ref()) {
            for wanted in running
                .listen
                .iter()
                .filter_map(|i| self.listens.entries.get(usize::from(*i)))
            {
                match wanted {
                    Wanted::Zone(zone) => interest.add_zone(*zone),
                    Wanted::Equipment(equipment, alias) => {
                        interest.add_equipment(*equipment, alias.clone());
                    }
                    Wanted::Device(device, key) => interest.add_device(*device, key),
                }
            }
        }
        interest
    }

    /// The figures of the queues: the deliveries waiting here, the events dropped (the home's
    /// queue counts its own, `events_dropped`) and the settles merged.
    pub fn queue_figures(&self, events_waiting: usize, events_dropped: u32) -> QueueFigures {
        QueueFigures {
            waiting: u32::try_from(events_waiting + self.carry.len()).unwrap_or(u32::MAX),
            dropped: events_dropped.saturating_add(self.dropped),
            settles_merged: self.settles_merged,
        }
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        let id = Id::parse(id)?;
        self.slots.iter().position(|s| s.instance.id == id)
    }

    /// Drops the listen entries nobody listens to any more, once the table holds twice what is
    /// live: an instance that stops or changes its listen set leaves its entries behind until
    /// then.
    fn compact_listens(&mut self) {
        let live: usize = self
            .slots
            .iter()
            .filter_map(|s| s.running.as_ref())
            .map(|r| r.listen.len())
            .sum();
        if self.listens.entries.len() <= 2 * live + 64 {
            return;
        }
        let old = std::mem::take(&mut self.listens.entries);
        for running in self.slots.iter_mut().filter_map(|s| s.running.as_mut()) {
            running.listen = running
                .listen
                .iter()
                .filter_map(|i| old.get(usize::from(*i)))
                .filter_map(|wanted| self.listens.intern(wanted.clone()))
                .collect();
        }
        self.listens.entries.shrink_to_fit();
    }

    // ---- The clock ----

    /// After the start of an instance that runs on times of day (`timed`: it has a time of day
    /// timer) while the clock is not set: its log says so, once until the clock comes.
    pub(crate) fn note_no_clock(&mut self, id: Id, timed: bool, wall: u64) {
        let Some(slot) = self.slots.iter_mut().find(|slot| slot.instance.id == id) else {
            return;
        };
        if slot.waits_clock
            || slot.running.is_none()
            || !(timed || names_a_time(&slot.instance.params))
        {
            return;
        }
        slot.waits_clock = true;
        RecipeEngine::push_log(
            slot,
            &mut self.next_log_id,
            wall,
            Level::Warn,
            NO_CLOCK_LINE,
        );
    }

    /// The clock is set: the instances that were told it was not are told it is.
    pub(crate) fn clock_set(&mut self, wall: u64) {
        for slot in self.slots.iter_mut().filter(|slot| slot.waits_clock) {
            slot.waits_clock = false;
            RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Info, CLOCK_LINE);
        }
    }

    // ---- The log ----

    fn push_log(slot: &mut Slot, next_id: &mut u64, wall: u64, level: Level, message: &str) {
        if slot.log.len() >= MAX_LOG_ENTRIES {
            slot.log.pop_front();
        }
        slot.unsaved = true;
        *next_id += 1;
        slot.log.push_back(RecipeLogEntry {
            id: *next_id,
            instance_id: slot.instance.id,
            timestamp: wall,
            message: cut(message, MAX_LOG_MESSAGE_BYTES).into(),
            level,
        });
    }

    /// Writes a line of the core in the log of an instance; nothing when it is gone.
    pub(crate) fn log_line(&mut self, id: &Id, wall: u64, level: Level, message: &str) {
        if let Some(slot) = self.slots.iter_mut().find(|s| s.instance.id == *id) {
            RecipeEngine::push_log(slot, &mut self.next_log_id, wall, level, message);
        }
    }

    fn push_lines(slot: &mut Slot, next_id: &mut u64, wall: u64, lines: Vec<(Level, String)>) {
        for (level, message) in lines {
            RecipeEngine::push_log(slot, next_id, wall, level, &message);
        }
    }

    /// Tells a client that the instance stopped (it was running).
    fn announce_stopped(live: &Option<LiveHandle>, slot: &Slot) {
        let (id, recipe) = (slot.instance.id, &slot.instance.recipe_id);
        announce(live, || EngineEvent::RecipeInstanceStopped {
            instance_id: id,
            recipe_id: recipe.clone(),
        });
    }

    fn announce_state_changed(live: &Option<LiveHandle>, slot: &Slot) {
        let (id, recipe) = (slot.instance.id, &slot.instance.recipe_id);
        announce(live, || EngineEvent::RecipeInstanceStateChanged {
            instance_id: id,
            recipe_id: recipe.clone(),
        });
    }

    /// `POST /recipe-instances/:id/actions`: no recipe declares an action, so a running instance
    /// accepts any and ignores it; one that does not run (or does not exist) is 400.
    pub fn action(&self, id: &str) -> Outcome<()> {
        let running = Id::parse(id).is_some_and(|id| self.is_running(&id));
        if running {
            Ok(())
        } else {
            Err(Failure::new(400, "Instance not running"))
        }
    }

    // ---- Loading ----

    /// Takes the instances read from storage, not started: at most `MAX_INSTANCES`, an id seen
    /// twice dropped (the log says so).
    pub fn load(&mut self, list: Vec<RecipeInstance>) {
        for instance in list {
            if self.slots.len() >= MAX_INSTANCES {
                log::warn!(
                    "recipes: more than {MAX_INSTANCES} instances, {} dropped",
                    instance.id
                );
                continue;
            }
            if self.slots.iter().any(|s| s.instance.id == instance.id) {
                log::warn!("recipes: instance {} is there twice, dropped", instance.id);
                continue;
            }
            self.slots.push(Slot {
                instance,
                running: None,
                log: VecDeque::new(),
                restored: None,
                watched: 0,
                urgent: false,
                waits_clock: false,
                unsaved: false,
            });
        }
    }

    /// Adds a script recipe the loader made (spec 041, R3.8): refused when its id is a built-in
    /// recipe's or a script's already loaded, or when `MAX_SCRIPT_RECIPES` are loaded. The index
    /// it takes: the runners keep its recipe at the same one.
    pub(crate) fn add_script(&mut self, origin: ScriptOrigin) -> Result<usize, String> {
        let info = Arc::clone(&origin.info);
        let names = Native::names_of_text(&info);
        match provider_of(&self.natives, &names.id) {
            Some(Provider::Native(index)) if self.natives[index].is_script() => {
                return Err(format!("id {} is already loaded", names.id));
            }
            Some(_) => return Err(format!("id {} is a built-in recipe", names.id)),
            None => {}
        }
        if self.natives.iter().filter(|n| n.is_script()).count() >= MAX_SCRIPT_RECIPES {
            return Err(format!(
                "too many script recipes (at most {MAX_SCRIPT_RECIPES})"
            ));
        }
        self.natives.push(Native {
            names,
            info,
            script: Some(ScriptMeta {
                source: origin.source,
                limit: origin.limit,
                declared: origin.declared,
                failed: None,
                restarts: Vec::new(),
                to_start: Vec::new(),
            }),
        });
        Ok(self.natives.len() - 1)
    }

    /// Adds a recipe linked into the program (the tests' own): its definition, its index.
    #[cfg(test)]
    pub(crate) fn add_plain(&mut self, info: &str) -> usize {
        self.natives.push(Native::plain(info));
        self.natives.len() - 1
    }

    /// What the runners' side must do next, and forget it.
    pub(crate) fn take_cmds(&mut self) -> Vec<RunnerCmd> {
        std::mem::take(&mut self.cmds)
    }

    /// True when the runners' side has something to do (see `take_cmds`).
    pub(crate) fn has_cmds(&self) -> bool {
        !self.cmds.is_empty()
    }
}
