//! `ScriptRecipe`: a script recipe as one more implementation of the SDK's `Recipe` trait (spec
//! 041). It owns the recipe's QuickJS context (in the engine's one runtime, spec 058), calls the
//! thin layer's entry points (`shim.js`: start, call, settle, stop) for each instance, and serves
//! the one native function the layer reaches the engine through, `N(op, handle, generation, ...)`.
//! What each instance keeps (handlers, timers, state) is its book (`book.rs`), in Rust, and the
//! slots' ids are held in the instance table (the allow-list), never in the script. The engine
//! chooses the handlers and the timers a call runs, and builds the end of the call itself.

use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rquickjs::function::Rest;
use rquickjs::{Array, Atom, Context, Ctx, Exception, FromJs, Function, IntoJs, Object, Value};
use scoped_tls_hkt::scoped_thread_local;
use serde::Deserialize;
use serde_json::json;
use solite_recipe_sdk::bounds::{MAX_LISTEN_DEVICES, MAX_LISTEN_EQUIPMENTS, MAX_STATE_BYTES};
use solite_recipe_sdk::duration::parse_duration;
use solite_recipe_sdk::{
    Change, Clock, Deadline, Event, EventValue, Host, Level, ListenEntry, OrderStatus, Pruned,
    Recipe, RecipeError, RunStats, Update,
};

use super::book::{Book, NewTimer, Refusal, ZONE_ALIASES};
use super::limits::{
    self, Gate, MAX_ALIAS_BYTES, MAX_BOOK_STEP, MAX_END_LINE_BYTES, MAX_LOG_LINES_PER_CALL,
    MAX_TIMERS, SCRIPT_CALL_LIMIT_MS, ScriptRuntimes,
};
use super::shared::{Entered, SharedRuntime, Slot};
use super::slots::{self, SlotDef, SlotIds, SlotKind};
use crate::home::CLOCK_SET_AFTER_MS;
use crate::recipes::ScriptClock;

// What the host functions reach while a call runs: the host of the call, the instance table (the
// allow-list, with each instance's book), the gate, the call's clock and its output. Set around
// each call into the context, on the calling thread.
struct CallCx<'a> {
    host: &'a dyn Host,
    instances: &'a [Instance],
    /// The recipe's place in the runtime: a book operation is checked against its share and
    /// charged to it (spec 098).
    slot: &'a Slot,
    gate: &'a Gate,
    /// The equipments and zones `validate` may read the facts of: the ones the params it is given
    /// name, as the host resolved them. Empty outside `validate`.
    named: &'a [String],
    /// The call's clocks: the monotonic one and the wall one, and whether the wall clock is set.
    mono: u64,
    wall: u64,
    set: bool,
    /// What the call outputs: it belongs to the call, not to an instance (`validate` has none).
    out: RefCell<CallOut>,
}

/// The output of one call: the log lines (at most `MAX_LOG_LINES_PER_CALL`, each at most
/// `MAX_END_LINE_BYTES`), whether more were dropped, and the failure of the recipe, if any.
#[derive(Debug, Default)]
struct CallOut {
    logs: Vec<(u8, String)>,
    dropped: bool,
    fail: Option<String>,
}

scoped_thread_local!(static CALL: for<'a> &'a CallCx<'a>);

/// A motion sensor of an instance's zone: the (device, key) whose reports it listens to, and the
/// equipment that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sensor {
    device: String,
    key: String,
    equipment: String,
}

/// What the engine keeps of one instance of a script recipe, besides what lives in the context:
/// its book (handlers, timers, state) and what it resolved.
#[derive(Debug)]
struct Instance {
    handle: u32,
    /// The zone and equipment slots, with the ids the script may reach.
    slots: Vec<SlotIds>,
    /// The motion sensors, resolved when the script listens to motion reports.
    sensors: Vec<Sensor>,
    /// The timers as the last accepted end of a call left them: the next monotonic due time, and
    /// the times of day (hour, minute, the wall time they last fired). The deadline the engine asks
    /// for is this, never a half-finished call's book.
    next_mono: Option<u64>,
    at_timers: Vec<(u32, u32, Option<u64>)>,
    /// The listen set is not kept here: the engine holds it, and a call that leaves it as it was
    /// says nothing of it. The book is locked per operation, never across a call into JavaScript.
    book: Arc<Mutex<Book>>,
    /// What of the book is charged to the recipe's share now (`Book::heap_bytes` as last
    /// settled): the charge follows the book, and goes back in full when the instance does.
    charged: AtomicUsize,
}

impl Instance {
    /// Brings the share's charge of this book to `now` bytes (the book's `heap_bytes`).
    fn recharge_to(&self, slot: &Slot, now: usize) {
        let before = self.charged.swap(now, Ordering::Relaxed);
        if now >= before {
            slot.add_books(now - before);
        } else {
            slot.sub_books(before - now);
        }
    }

    fn slot(&self, name: &str) -> Option<&SlotIds> {
        self.slots.iter().find(|s| s.name == name)
    }

    fn zone(&self) -> Option<&str> {
        self.slot("zone")
            .and_then(|s| s.ids.first())
            .map(String::as_str)
    }

    fn book(&self) -> std::sync::MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a call leaves, built from the instance's book and the call's output.
#[derive(Debug, Deserialize)]
struct End {
    /// The log lines: level (0 info, 1 warn, 2 error) and text.
    g: Option<Vec<(u8, String)>>,
    /// The state text, when it changed.
    s: Option<String>,
    /// The listen set, when it changed.
    l: Option<ListenJson>,
    d: DeadlineJson,
    /// A failure of the recipe (a stack overflow, no memory).
    f: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ListenJson {
    e: Vec<(String, String)>,
    z: bool,
    m: bool,
}

#[derive(Debug, Deserialize)]
struct DeadlineJson {
    m: Option<f64>,
    a: Vec<(u32, u32, Option<f64>)>,
}

/// The largest instant (milliseconds) a timer of a script may name: 2^53, what a JavaScript number
/// holds exactly. Over it, or negative, or not a number, the end of the call is refused.
const MAX_INSTANT_MS: f64 = 9_007_199_254_740_992.0;

fn sane_instant(ms: f64) -> bool {
    ms.is_finite() && (0.0..=MAX_INSTANT_MS).contains(&ms)
}

/// What the engine accepts of the end of a call, whatever the script did to the objects the shim
/// builds it from: the state is a JSON object of at most `MAX_STATE_BYTES`, at most `MAX_TIMERS`
/// timers (times of day within a day, instants that a clock can read), at most
/// `MAX_LOG_LINES_PER_CALL` lines and the one that says some were dropped, aliases of at most
/// `MAX_ALIAS_BYTES`. The reason when it is not.
fn validate_end(end: &End) -> Result<(), String> {
    let bad = |what: &str| Err(format!("bad end of call: {what}"));
    if end.f.as_ref().is_some_and(|f| f.len() > 100) {
        return bad("the failure is too long");
    }
    if let Some(lines) = &end.g {
        if lines.len() > MAX_LOG_LINES_PER_CALL + 1 {
            return bad("too many log lines");
        }
        if lines
            .iter()
            .any(|(_, text)| text.len() > MAX_END_LINE_BYTES)
        {
            return bad("a log line is too long");
        }
    }
    if let Some(state) = &end.s {
        if state.len() > MAX_STATE_BYTES {
            return bad(&format!("the state is over {MAX_STATE_BYTES} bytes"));
        }
        let object =
            state.starts_with('{') && serde_json::from_str::<serde::de::IgnoredAny>(state).is_ok();
        if !object {
            return bad("the state is not a JSON object");
        }
    }
    if let Some(listen) = &end.l {
        if listen.e.len() > MAX_LISTEN_EQUIPMENTS {
            return bad("too many listened equipments");
        }
        if listen
            .e
            .iter()
            .any(|(_, alias)| alias.len() > MAX_ALIAS_BYTES)
        {
            return bad("an alias is too long");
        }
    }
    if end.d.m.is_some_and(|m| !sane_instant(m)) {
        return bad("a timer's time is out of range");
    }
    if end.d.a.len() > MAX_TIMERS {
        return bad("too many timers");
    }
    if end
        .d
        .a
        .iter()
        .any(|(h, m, last)| *h >= 24 || *m >= 60 || last.is_some_and(|l| !sane_instant(l)))
    {
        return bad("a time of day is out of range");
    }
    Ok(())
}

/// An argument of a call into the thin layer.
#[derive(Clone)]
enum Arg {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
}

impl<'js> IntoJs<'js> for Arg {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        match self {
            Arg::Null => Ok(Value::new_null(ctx.clone())),
            Arg::Bool(b) => Ok(Value::new_bool(ctx.clone(), b)),
            Arg::Number(n) => Ok(Value::new_float(ctx.clone(), n)),
            Arg::Text(text) => text.into_js(ctx),
        }
    }
}

fn arg_of(value: &EventValue) -> Arg {
    match value {
        EventValue::Null => Arg::Null,
        EventValue::Bool(b) => Arg::Bool(*b),
        EventValue::Number(n) => Arg::Number(*n),
        EventValue::Text(text) => Arg::Text(text.clone()),
    }
}

/// What a call into the context does.
enum Op<'a> {
    Start {
        params: &'a str,
        state: &'a str,
        generation: u32,
    },
    Event {
        kind: u8,
        a: Arg,
        b: Arg,
        c: Arg,
    },
    Tick,
}

mod native;
use native::run_op;
pub(super) use native::{OPS, register};

/// The global the shim's entry points are kept under (see `shim.js`).
pub(super) const SHIM_GLOBAL: &str = "__solite_shim";

/// What the loader hands `ScriptRecipe::assemble`.
pub(super) struct Parts {
    pub ctx: Context,
    pub slot: Slot,
    pub info: Arc<str>,
    pub defs: Vec<SlotDef>,
    pub has_validate: bool,
}

/// A script recipe: its context in the engine's runtime, the declared slots and the instances.
pub struct ScriptRecipe {
    // Field order is drop order: the context goes first, then the slot (which collects what the
    // context left and gives the share back), then the runtime when this is its last holder.
    ctx: Context,
    slot: Slot,
    /// The `RecipeInfo`, as JSON text: one block, where a `Value` tree is hundreds of small ones
    /// (on the box, every block of 4 KB or less goes to the internal RAM). Parsed when asked for:
    /// the API's recipe list, a settle, the engine's registry.
    info: Arc<str>,
    defs: Vec<SlotDef>,
    has_validate: bool,
    instances: Vec<Instance>,
    /// The generation the next started instance gets: an API object of an instance that stopped
    /// carries an older one, whatever handle the engine gave again.
    next_gen: u32,
    /// Calls, time and memory counted for the box's `scripts:` line.
    counters: Mutex<Counters>,
}

/// What `run_stats` reports: totals since the recipe was loaded.
#[derive(Debug, Default, Clone, Copy)]
struct Counters {
    calls: u64,
    total_us: u64,
    max_us: u64,
    held: usize,
    peak: usize,
}

impl std::fmt::Debug for ScriptRecipe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptRecipe")
            .field("instances", &self.instances.len())
            .finish()
    }
}

/// The text of a JavaScript exception, for a log line.
pub(super) fn describe(ctx: &Ctx<'_>, error: rquickjs::Error) -> String {
    if matches!(error, rquickjs::Error::Exception) {
        let thrown = ctx.catch();
        // QuickJS could not even build the exception: it ran out of memory.
        if thrown.type_of() == rquickjs::Type::Uninitialized {
            return "out of memory".to_string();
        }
        if let Some(exception) = thrown.as_exception()
            && let Some(message) = exception.message()
        {
            return message;
        }
        if let Some(text) = thrown.as_string().and_then(|s| s.to_string().ok()) {
            return text;
        }
        return format!("an exception ({thrown:?})");
    }
    error.to_string()
}

impl ScriptRecipe {
    /// Assembled by the loader.
    pub(super) fn assemble(parts: Parts) -> ScriptRecipe {
        let loaded = parts.slot.held();
        ScriptRecipe {
            counters: Mutex::new(Counters {
                held: loaded,
                peak: loaded,
                ..Counters::default()
            }),
            ctx: parts.ctx,
            slot: parts.slot,
            info: parts.info,
            defs: parts.defs,
            has_validate: parts.has_validate,
            instances: Vec::new(),
            next_gen: 0,
        }
    }

    /// Loads a script into a runtime of its own (the engine's `load_script` loads into its one
    /// runtime): the recipe, and what the host prints of it. The error is the reason, with no
    /// `Script recipe invalid: ` in front (the engine's `load_script` adds it).
    pub fn load(
        source: &str,
        runtimes: &Arc<dyn ScriptRuntimes>,
        clock: &ScriptClock,
    ) -> Result<(ScriptRecipe, super::ScriptSummary), String> {
        let shared = SharedRuntime::new(runtimes.as_ref(), clock)?;
        super::load::load(source, &shared, super::load::Rules::BUILT_IN)
    }

    /// The same under the rules of an installed script (spec 042 R1.3, R1.4): an id of 1 to 32
    /// characters and a `version` that is `x.y.z`.
    pub fn load_installed(
        source: &str,
        runtimes: &Arc<dyn ScriptRuntimes>,
        clock: &ScriptClock,
    ) -> Result<(ScriptRecipe, super::ScriptSummary), String> {
        let shared = SharedRuntime::new(runtimes.as_ref(), clock)?;
        super::load::load(source, &shared, super::load::Rules::INSTALLED)
    }

    /// The definition's text, shared with the engine's record of the recipe (one copy).
    pub(crate) fn info_arc(&self) -> Arc<str> {
        Arc::clone(&self.info)
    }

    /// The bytes this recipe holds in the runtime now: its share, as counted.
    pub fn held_bytes(&self) -> usize {
        self.slot.held()
    }

    /// QuickJS's memory accounting of the runtime this recipe is in (its own, for the measures).
    pub fn memory_usage(&self) -> rquickjs::qjs::JSMemoryUsage {
        self.slot.shared().memory_usage()
    }

    /// The share this recipe may hold, in bytes.
    fn limit(&self) -> usize {
        self.slot.shared().share_limit()
    }

    fn gate(&self) -> &Gate {
        self.slot.shared().gate()
    }

    /// The bytes the books of this recipe's instances hold on the heap (the memory measures').
    #[doc(hidden)]
    pub fn book_bytes(&self) -> usize {
        self.instances.iter().map(|i| i.book().heap_bytes()).sum()
    }

    /// What is left of this recipe's share and of the runtime's limit, in bytes (the test of a
    /// start refused for want of room). Not part of the engine.
    #[doc(hidden)]
    pub fn room_for_test(&self) -> (usize, usize) {
        let shared = self.slot.shared();
        (
            shared.share_limit().saturating_sub(self.slot.held()),
            shared.limit().saturating_sub(shared.total_held()),
        )
    }

    /// Charges `bytes` of book to this recipe with no instance behind them: the Mac fails a recipe
    /// left within a tenth of its share by the load or the call that took it there, so the room a
    /// start needs is taken from the share this way. Not part of the engine.
    #[doc(hidden)]
    pub fn charge_books_for_test(&self, bytes: usize) {
        self.slot.add_books(bytes);
        self.refresh_held();
    }

    /// Instances running in this recipe.
    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }

    /// Calls a host function of the engine with `handle`, as a script that forged one would: the
    /// call is refused and fails the recipe (the test of the allow-list). Not part of the engine.
    #[doc(hidden)]
    pub fn call_host_with_handle(&self, host: &dyn Host, handle: u32) -> Result<(), RecipeError> {
        let entered = self.slot.begin(SCRIPT_CALL_LIMIT_MS);
        let cx = self.call_cx(host, &[], Clock { mono: 0, wall: 0 });
        let refused = CALL.set(&cx, || CALL.with(|cx| cx.instance(handle).is_err()));
        self.after_call_check(entered)?;
        if refused {
            return Err(RecipeError::instance("refused"));
        }
        Ok(())
    }

    /// The failure of the recipe the call left, if it did: stopped from outside, an allocation
    /// refused, or the runtime holding nearly all its memory after the call.
    fn after_call_check(&self, entered: Entered<'_>) -> Result<(), RecipeError> {
        let after = self.slot.end(entered, true);
        if let Some(reason) = self.gate().take() {
            return Err(RecipeError::recipe(reason.to_string()));
        }
        {
            let mut counters = self.counters.lock().unwrap_or_else(PoisonError::into_inner);
            counters.held = after.now;
            counters.peak = counters.peak.max(after.at_end);
        }
        if after.refused || after.exhausted {
            return Err(RecipeError::recipe(format!(
                "out of memory (limit {} KB)",
                self.limit() / 1024
            )));
        }
        Ok(())
    }

    fn call_cx<'a>(&'a self, host: &'a dyn Host, named: &'a [String], clock: Clock) -> CallCx<'a> {
        CallCx {
            host,
            instances: &self.instances,
            slot: &self.slot,
            gate: self.gate(),
            named,
            mono: clock.mono,
            wall: clock.wall,
            set: clock.wall >= CLOCK_SET_AFTER_MS,
            out: RefCell::new(CallOut::default()),
        }
    }

    /// One call into an instance: the thin layer's entry point, the callbacks the book chooses, the
    /// pending jobs, `settle`, then the end of the call built from the book. The lines the script
    /// logged go to the host's log; an error of the script is the instance's (`Script error: ...`),
    /// a failure of the recipe is the error's kind.
    fn call(
        &self,
        host: &dyn Host,
        handle: u32,
        op: Op<'_>,
        clock: Clock,
    ) -> Result<End, RecipeError> {
        // What runs while the script does is kept small, and what comes after is another function:
        // a frame lives as long as its function, on the engine thread's stack, below which the
        // script's own stack is counted.
        let entered = self.slot.begin(SCRIPT_CALL_LIMIT_MS);
        let began = std::time::Instant::now();
        let cx = self.call_cx(host, &[], clock);
        let raw = CALL.set(&cx, || {
            self.ctx.with(|ctx| self.enter(&ctx, &cx, handle, op))
        });
        self.finish(host, handle, entered, began, cx, raw)
    }

    /// The script's part of a call: the thin layer's entry point, the pending jobs, `settle`.
    #[inline(never)]
    fn enter(
        &self,
        ctx: &Ctx<'_>,
        cx: &CallCx<'_>,
        handle: u32,
        op: Op<'_>,
    ) -> Result<String, String> {
        let run = || -> rquickjs::Result<String> {
            let entry: Object = ctx.globals().get(SHIM_GLOBAL)?;
            let instance = cx
                .instances
                .iter()
                .find(|i| i.handle == handle)
                // An instance the engine dropped is called by no one; this is what a call on it
                // has always said.
                .ok_or_else(|| throw(ctx, "cannot read property 'timers' of undefined"))?;
            instance.book().begin(cx.set, cx.wall);
            let status = run_op(ctx, cx, &entry, instance, op)?;
            // The promises' jobs run after the call, within its limits.
            while ctx.execute_pending_job() {}
            if self.gate().is_killed() {
                return Ok(status);
            }
            entry.get::<_, Function>("settle")?.call::<_, ()>(())?;
            Ok(status)
        };
        let result = run().map_err(|e| describe(ctx, e));
        // The runtime has one queue of promise jobs for every context: whatever this call left in
        // it (a call the gate stopped, or one that threw, never reached its own drain) runs now,
        // under this recipe's slot and deadline, never in another's call. A stopped call's
        // deadline is past, so each job is stopped at its first check.
        while ctx.execute_pending_job() {}
        result
    }

    /// What follows the script: the check of the runtime, the counters, the end of the call built
    /// from the book and the lines logged to the host.
    #[inline(never)]
    fn finish(
        &self,
        host: &dyn Host,
        handle: u32,
        entered: Entered<'_>,
        began: std::time::Instant,
        cx: CallCx<'_>,
        raw: Result<String, String>,
    ) -> Result<End, RecipeError> {
        // The check after the call (the memory read, the collector) is part of the call's time:
        // the engine waits for it as for the script.
        let checked = self.after_call_check(entered);
        {
            let us = u64::try_from(began.elapsed().as_micros()).unwrap_or(u64::MAX);
            let mut counters = self.counters.lock().unwrap_or_else(PoisonError::into_inner);
            counters.calls += 1;
            counters.total_us = counters.total_us.saturating_add(us);
            counters.max_us = counters.max_us.max(us);
        }
        checked?;
        let status = raw.map_err(|m| classify(m, self.limit()))?;
        // The end of the call is built here, from the book: the engine still checks it, as an
        // invariant, before it keeps any of it.
        let out = cx.out.take();
        let end = self.end_of(handle, out)?;
        validate_end(&end).map_err(RecipeError::recipe)?;
        for (level, text) in end.g.iter().flatten() {
            let level = match level {
                0 => Level::Info,
                1 => Level::Warn,
                _ => Level::Error,
            };
            host.log(level, text);
        }
        if status.is_empty()
            && let Some(reason) = &end.f
        {
            return Err(RecipeError::recipe(reason.clone()));
        }
        match status.split_once(':') {
            None => Ok(end),
            Some(("f", reason)) => Err(RecipeError::recipe(reason)),
            // The engine gets no update of a call that failed: what it carried (a state the script
            // set before it threw) is given again by the next one.
            Some(("e", message)) => {
                self.unsend(handle);
                Err(RecipeError::instance(format!("Script error: {message}")))
            }
            Some(_) => {
                self.unsend(handle);
                Err(RecipeError::instance("Script error: bad answer"))
            }
        }
    }

    /// The end of a call: the log lines, the failure, the state and the listen set when they
    /// changed, the timers.
    fn end_of(&self, handle: u32, out: CallOut) -> Result<End, RecipeError> {
        let instance = self
            .instances
            .iter()
            .find(|i| i.handle == handle)
            .ok_or_else(|| RecipeError::instance("Script error: the instance is gone"))?;
        let mut logs = out.logs;
        if out.dropped {
            logs.push((1, "Log lines dropped".to_string()));
        }
        let mut book = instance.book();
        // The charge follows what the call did to the book (a shrink included).
        instance.recharge_to(&self.slot, book.heap_bytes());
        Ok(End {
            g: (!logs.is_empty()).then_some(logs),
            s: book.state_changed(),
            l: book
                .listen(&instance.slots)
                .map(|(e, z, m)| ListenJson { e, z, m }),
            d: DeadlineJson {
                m: book.next_mono().map(|m| m as f64),
                a: book
                    .at_timers()
                    .into_iter()
                    .map(|(h, m, last)| (h, m, last.map(|l| l as f64)))
                    .collect(),
            },
            f: out.fail,
        })
    }

    /// Keeps what a call left of an instance and says what the engine is to keep: `Some` when the
    /// state or the listen set changed (or `always`).
    fn apply(&mut self, host: &dyn Host, handle: u32, end: End, always: bool) -> Option<Update> {
        let instance = self.instances.iter_mut().find(|i| i.handle == handle)?;
        instance.next_mono = end.d.m.map(|m| m as u64);
        instance.at_timers = end
            .d
            .a
            .iter()
            .map(|(h, m, last)| (*h, *m, last.map(|l| l as u64)))
            .collect();
        let mut changed = always;
        if end.s.is_some() {
            changed = true;
        }
        let mut listened = None;
        if let Some(listen) = end.l {
            instance.sensors = if listen.m {
                instance
                    .zone()
                    .map(|zone| resolve_sensors(host, zone))
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let mut entries = Vec::new();
            if listen.z
                && let Some(zone) = instance.zone()
            {
                entries.push(ListenEntry::Zone {
                    zone: zone.to_string(),
                });
            }
            // Only equipments of the instance's own slots, whatever the script's side says.
            let own: Vec<&String> = instance
                .slots
                .iter()
                .filter(|s| s.kind == SlotKind::Equipment)
                .flat_map(|s| &s.ids)
                .collect();
            entries.extend(
                listen
                    .e
                    .into_iter()
                    .filter(|(equipment, _)| own.contains(&equipment))
                    .take(MAX_LISTEN_EQUIPMENTS)
                    .map(|(equipment, alias)| ListenEntry::Equipment { equipment, alias }),
            );
            for sensor in &instance.sensors {
                let entry = ListenEntry::Device {
                    device: sensor.device.clone(),
                    key: sensor.key.clone(),
                };
                if !entries.contains(&entry) {
                    entries.push(entry);
                }
            }
            listened = Some(entries);
            changed = true;
        }
        // The state travels only when it changed since the engine was last given it (the book's
        // `sent` hash, already in `end.s`), or when the call is a start or a refresh: the engine
        // keeps no copy of it (spec 098), a start's is `Some` because the book is new.
        changed.then_some(Update {
            state: end.s,
            listen: listened,
        })
    }

    /// The new instance of a start: its book is checked and charged like a growing operation (spec
    /// 098, R2), the empty book and the state it is given back (at most `MAX_STATE_BYTES`), and the
    /// instance joins the table. Its own function: the locals of the book and the instance do not
    /// stay in the frame of `start_with_state` while the script runs, deeper on the same stack.
    #[inline(never)]
    fn admit(
        &mut self,
        slots: Vec<SlotIds>,
        handle: u32,
        generation: u32,
        state: &str,
    ) -> Result<(), RecipeError> {
        let book = Book::new(generation);
        let charge = book.heap_bytes();
        let need = charge + state.len().min(MAX_STATE_BYTES);
        if !self.slot.book_fits(need, None) {
            self.refresh_held();
            return Err(RecipeError::recipe(format!(
                "out of memory (limit {} KB)",
                self.limit() / 1024
            )));
        }
        let instance = Instance {
            handle,
            slots,
            sensors: Vec::new(),
            next_mono: None,
            at_timers: Vec::new(),
            book: Arc::new(Mutex::new(book)),
            charged: AtomicUsize::new(0),
        };
        instance.recharge_to(&self.slot, charge);
        self.instances.push(instance);
        Ok(())
    }

    /// The held bytes the counters report follow the share now (an instance gone gives its book
    /// back at once).
    fn refresh_held(&self) {
        let mut counters = self.counters.lock().unwrap_or_else(PoisonError::into_inner);
        counters.held = self.slot.held();
    }

    /// The state the instance's last end of call carried is not known to the engine (the call
    /// failed after it): the next end of a call gives it again.
    fn unsend(&self, handle: u32) {
        if let Some(instance) = self.instances.iter().find(|i| i.handle == handle) {
            instance.book().unsend();
        }
    }

    /// The instance is forgotten, here and in the context.
    fn drop_instance(&mut self, handle: u32, in_context: bool) {
        // The book's charge goes back to the share before the book drops.
        if let Some(instance) = self.instances.iter().find(|i| i.handle == handle) {
            instance.recharge_to(&self.slot, 0);
        }
        self.instances.retain(|i| i.handle != handle);
        self.refresh_held();
        if !in_context {
            return;
        }
        let entered = self.slot.begin(SCRIPT_CALL_LIMIT_MS);
        self.ctx.with(|ctx| {
            let stopped = ctx
                .globals()
                .get::<_, Object>(SHIM_GLOBAL)
                .and_then(|entry| entry.get::<_, Function>("stop")?.call::<_, ()>((handle,)));
            if let Err(error) = stopped {
                log::warn!("script recipe: stop failed: {}", describe(&ctx, error));
            }
        });
        // The jobs the stop queued run now, under this recipe's slot and deadline (the queue is the
        // runtime's, not the context's).
        self.ctx.with(|ctx| while ctx.execute_pending_job() {});
        self.slot.end(entered, false);
        // A stop that ran out of time is not the recipe's failure: nothing runs any more.
        self.gate().take();
    }

    /// The script's own `validate` first, then the host's checks of the params (spec 046, R3): a
    /// refusal the script makes carries its text. A `validate` that throws or runs out of its time
    /// on settings of the wrong shape gives way to the host's check, whose text is then the answer;
    /// the settings that check lets through get the script's failure. A script can never make a
    /// setting pass that the slot definitions refuse.
    fn check(&self, host: &dyn Host, params: &serde_json::Value) -> Result<(), RecipeError> {
        let failure = if self.has_validate {
            match self.run_validate(host, params) {
                Ok(None) => None,
                Ok(Some(text)) => return Err(RecipeError::instance(text)),
                Err(error) => Some(error),
            }
        } else {
            None
        };
        slots::validate_params(&self.defs, host, params).map_err(RecipeError::instance)?;
        failure.map_or(Ok(()), Err)
    }

    /// The script's `validate`: `Ok(None)` passes, `Ok(Some(text))` is its refusal, `Err` is a
    /// failure of the script (an exception) or of the recipe (a limit).
    fn run_validate(
        &self,
        host: &dyn Host,
        params: &serde_json::Value,
    ) -> Result<Option<String>, RecipeError> {
        let (parsed, slots) = slots::resolve(&self.defs, params);
        let named: Vec<String> = slots
            .iter()
            .filter(|s| matches!(s.kind, SlotKind::Equipment | SlotKind::Zone))
            .flat_map(|s| s.ids.iter().cloned())
            .collect();
        let entered = self.slot.begin(SCRIPT_CALL_LIMIT_MS);
        // `validate` has no clock of the home: the wall time reads 0 (not set).
        let mono = (self.slot.shared().clock())();
        let cx = self.call_cx(host, &named, Clock { mono, wall: 0 });
        let text = parsed.to_string();
        let raw = CALL.set(&cx, || {
            self.ctx.with(|ctx| {
                let run = || -> rquickjs::Result<String> {
                    let entry: Object = ctx.globals().get(SHIM_GLOBAL)?;
                    let status: String = entry
                        .get::<_, Function>("validate")?
                        .call((text.as_str(),))?;
                    while ctx.execute_pending_job() {}
                    Ok(status)
                };
                let result = run().map_err(|e| describe(&ctx, e));
                // The runtime has one queue of promise jobs for every context: whatever this call
                // left in it (a call the gate stopped, or one that threw, never reached its own
                // drain) runs now, under this recipe's slot and deadline, never in another's call.
                // A stopped call's deadline is past, so each job is stopped at its first check.
                while ctx.execute_pending_job() {}
                result
            })
        });
        self.after_call_check(entered)?;
        let status = raw.map_err(|m| classify(m, self.limit()))?;
        match status.split_once(':') {
            None => Ok(None),
            Some(("v", text)) => Ok(Some(text.to_string())),
            Some(("f", reason)) => Err(RecipeError::recipe(reason)),
            Some(("e", message)) => Err(RecipeError::instance(format!("Script error: {message}"))),
            Some(_) => Err(RecipeError::instance("Script error: bad answer")),
        }
    }
}

/// What a call that ended in an exception is: the recipe's failure for what the limits do inside
/// QuickJS, else an error of the script.
fn classify(message: String, limit: usize) -> RecipeError {
    if message.contains("out of memory") {
        RecipeError::recipe(format!("out of memory (limit {} KB)", limit / 1024))
    } else if message.contains("call stack size") {
        RecipeError::recipe("stack overflow")
    } else {
        RecipeError::instance(format!("Script error: {message}"))
    }
}

impl Recipe for ScriptRecipe {
    fn run_stats(&self) -> Option<RunStats> {
        let counters = *self.counters.lock().unwrap_or_else(PoisonError::into_inner);
        Some(RunStats {
            instances: self.instances.len(),
            calls: counters.calls,
            total_us: counters.total_us,
            max_us: counters.max_us,
            held: counters.held,
            peak: counters.peak,
            book: self.book_bytes(),
        })
    }

    fn info(&self) -> serde_json::Value {
        serde_json::from_str(&self.info).unwrap_or(serde_json::Value::Null)
    }

    fn info_text(&self) -> String {
        self.info.to_string()
    }

    fn validate(&self, host: &dyn Host, params: &serde_json::Value) -> Result<(), RecipeError> {
        self.check(host, params)
    }

    fn start(
        &mut self,
        host: &dyn Host,
        handle: u32,
        params: &serde_json::Value,
        clock: Clock,
    ) -> Result<Update, RecipeError> {
        self.start_with_state(host, handle, params, clock, "{}")
    }

    fn start_with_state(
        &mut self,
        host: &dyn Host,
        handle: u32,
        params: &serde_json::Value,
        clock: Clock,
        state: &str,
    ) -> Result<Update, RecipeError> {
        self.check(host, params)?;
        let (parsed, slots) = slots::resolve(&self.defs, params);
        self.drop_instance(handle, true);
        let params_text = parsed.to_string();
        self.next_gen = self.next_gen.wrapping_add(1);
        let generation = self.next_gen;
        self.admit(slots, handle, generation, state)?;
        let op = Op::Start {
            params: &params_text,
            state,
            generation,
        };
        match self.call(host, handle, op, clock) {
            // The book always gives the listen set of a start: without it the instance would be
            // deaf, so the end of the call is refused as any other corrupt one.
            Ok(end) if end.l.is_none() => {
                self.drop_instance(handle, false);
                Err(RecipeError::recipe("bad end of call: no listen set"))
            }
            Ok(end) => self
                .apply(host, handle, end, true)
                .ok_or_else(|| RecipeError::instance("Script error: the instance is gone")),
            Err(error) => {
                // A failure of the recipe drops the runtime: nothing to tell the context.
                let recipe_failed = error.kind == solite_recipe_sdk::ErrorKind::Recipe;
                self.drop_instance(handle, !recipe_failed);
                Err(error)
            }
        }
    }

    fn state(&self, handle: u32) -> Option<String> {
        self.instances
            .iter()
            .find(|i| i.handle == handle)
            .map(|i| i.book().served())
    }

    fn state_source(&self, handle: u32) -> Option<solite_recipe_sdk::StateSource> {
        let book = Arc::clone(&self.instances.iter().find(|i| i.handle == handle)?.book);
        Some(Arc::new(move || {
            Some(book.lock().unwrap_or_else(PoisonError::into_inner).served())
        }))
    }

    fn stop(&mut self, handle: u32) {
        self.drop_instance(handle, true);
    }

    fn on_event(
        &mut self,
        host: &dyn Host,
        handle: u32,
        event: &Event,
        clock: Clock,
    ) -> Result<Option<Update>, RecipeError> {
        let calls: Vec<Op<'static>> = match event {
            Event::Equipment {
                equipment,
                alias,
                value,
            } => vec![Op::Event {
                kind: 1,
                a: Arg::Text(equipment.clone()),
                b: Arg::Text(alias.clone()),
                c: arg_of(value),
            }],
            Event::Zone {
                motion, luminosity, ..
            } => vec![Op::Event {
                kind: 2,
                a: Arg::Null,
                b: Arg::Bool(*motion),
                c: luminosity.map_or(Arg::Null, |l| Arg::Number(l as f64)),
            }],
            Event::Device {
                device,
                key,
                value,
                was_active,
            } => self
                .instances
                .iter()
                .find(|i| i.handle == handle)
                .map(|i| {
                    i.sensors
                        .iter()
                        .filter(|s| s.device == *device && s.key == *key)
                        .map(|s| Op::Event {
                            kind: 3,
                            a: Arg::Text(s.equipment.clone()),
                            b: arg_of(value),
                            c: was_active.map_or(Arg::Null, Arg::Bool),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        let mut update: Option<Update> = None;
        for op in calls {
            let end = match self.call(host, handle, op, clock) {
                Ok(end) => end,
                Err(error) => {
                    // An earlier call's update is lost with the error: its state is sent again by
                    // the next one.
                    if update.is_some() {
                        self.unsend(handle);
                    }
                    return Err(error);
                }
            };
            if let Some(mut next) = self.apply(host, handle, end, false) {
                // A later call that left the listen set or the state as it was does not undo an
                // earlier one's change: the engine still has to hear of it.
                if let Some(earlier) = update {
                    if next.listen.is_none() {
                        next.listen = earlier.listen;
                    }
                    if next.state.is_none() {
                        next.state = earlier.state;
                    }
                }
                update = Some(next);
            }
        }
        Ok(update)
    }

    fn tick(
        &mut self,
        host: &dyn Host,
        handle: u32,
        clock: Clock,
    ) -> Result<Option<Update>, RecipeError> {
        let end = self.call(host, handle, Op::Tick, clock)?;
        Ok(self.apply(host, handle, end, false))
    }

    fn next_deadline(&self, host: &dyn Host, handle: u32) -> Deadline {
        let Some(instance) = self.instances.iter().find(|i| i.handle == handle) else {
            return Deadline::Never;
        };
        let (next_mono, at_timers) = (instance.next_mono, &instance.at_timers);
        let wall = at_timers
            .iter()
            .filter_map(|(h, m, last)| match last {
                // The clock was not set: the timer waits for it.
                None => Some(CLOCK_SET_AFTER_MS),
                Some(last) => next_at(*h, *m, *last, &|utc_ms| host.utc_offset_seconds(utc_ms)),
            })
            .min();
        if next_mono.is_none() && wall.is_none() {
            return Deadline::Never;
        }
        Deadline::At {
            mono: next_mono,
            wall,
        }
    }

    fn refresh(
        &mut self,
        host: &dyn Host,
        handle: u32,
        params: &serde_json::Value,
    ) -> Result<Update, RecipeError> {
        let (_, slots) = slots::resolve(&self.defs, params);
        // The script's own copy of its params (`api.params`) stays the object it was given at
        // start: only the engine's table changes, and the book counts its pairs again.
        if let Some(instance) = self.instances.iter_mut().find(|i| i.handle == handle) {
            instance.book().refreshed(&instance.slots, &slots);
            instance.slots = slots;
        }
        let end = self.end_of(handle, CallOut::default())?;
        validate_end(&end).map_err(RecipeError::recipe)?;
        self.apply(host, handle, end, true)
            .ok_or_else(|| RecipeError::instance("Script error: the instance is gone"))
    }

    fn prune(
        &self,
        _host: &dyn Host,
        params: &serde_json::Value,
        change: &Change,
    ) -> Option<Pruned> {
        // A deleted equipment leaves the slots through the engine's generic settle (the params
        // are already without it). A running instance restarts when the equipment was in a
        // required slot (it lost what it works with, as the built-in recipe's lost light); one
        // that lost an equipment of an optional slot (a button) is refreshed in place.
        let restart = change
            .pruned
            .iter()
            .any(|slot| self.defs.iter().any(|def| def.id == *slot && def.required));
        restart.then(|| Pruned {
            params: params.clone(),
            lines: Vec::new(),
            restart: true,
        })
    }
}

// ---- The host functions the shim reaches the engine through ----

impl CallCx<'_> {
    /// The instance of a handle. A handle that is not one of this recipe's instances is a forged
    /// one: the call is stopped and the recipe fails, whatever the script does with the error.
    fn instance(&self, handle: u32) -> Result<&Instance, String> {
        match self.instances.iter().find(|i| i.handle == handle) {
            Some(instance) => Ok(instance),
            None => {
                self.gate.kill(limits::Reason::ForgedHandle);
                Err("unknown instance".to_string())
            }
        }
    }
}

fn throw<'js>(ctx: &Ctx<'js>, message: &str) -> rquickjs::Error {
    Exception::throw_message(ctx, message)
}

/// The binding a recipe names, as the interface finds it (`binding-lookup.ts`, spec 124): for
/// `state`, the first of the `state` categories; else the first under the alias.
fn named<'a, T>(
    bindings: &'a [T],
    alias: &str,
    state: &[&str],
    of: impl for<'b> Fn(&'b T) -> (&'b str, Option<&'b str>),
) -> Option<&'a T> {
    let by_category = |b: &&T| of(b).1.is_some_and(|c| state.contains(&c));
    (alias == "state")
        .then(|| bindings.iter().find(by_category))
        .flatten()
        .or_else(|| bindings.iter().find(|b| of(b).0 == alias))
}

/// What `get` reads of an equipment: the value under the alias; for `state`, the data of the
/// category `light_state` first, as Sowel's `isAnyLightOn` does. The `state` of a light on
/// several modules is on when one of them is (spec 122).
fn read(host: &dyn Host, id: &str, alias: &str) -> EventValue {
    let Some(view) = host.equipment(id) else {
        return EventValue::Null;
    };
    if alias == "state"
        && view.kind.starts_with("light_")
        && let Some(state) = host.light_on(id)
    {
        return state;
    }
    let state = ["light_state"];
    named(&view.data_bindings, alias, &state, |b| {
        (&b.alias, b.category.as_deref())
    })
    .map_or(EventValue::Null, |b| b.value.clone())
}

/// What `order` does for one equipment: the order binding of the alias, for `state` a
/// `light_toggle` or `toggle_power` binding first (Sowel's `turnOnLights`); a disabled equipment
/// gets nothing and says nothing. The `state` and the `brightness` of a light on several modules
/// reach every module (spec 122): each is tried, and the first failure is the answer.
fn order_one(host: &dyn Host, id: &str, alias: &str, value: &serde_json::Value) -> OrderStatus {
    let Some(view) = host.equipment(id) else {
        return OrderStatus::NoBinding;
    };
    if !view.enabled {
        return OrderStatus::Disabled;
    }
    let toggle = ["light_toggle", "toggle_power"];
    let binding = named(&view.order_bindings, alias, &toggle, |b| {
        (&b.alias, b.category.as_deref())
    });
    let Some(binding) = binding else {
        return OrderStatus::NoBinding;
    };
    if matches!(alias, "state" | "brightness")
        && view.kind.starts_with("light_")
        && let Some(sends) = host.light_sends(&view.id, &binding.id, value)
    {
        let mut answer = OrderStatus::Sent;
        for (binding, value) in &sends {
            let status = host.order(&view.id, binding, value);
            if matches!(answer, OrderStatus::Sent) {
                answer = status;
            }
        }
        return answer;
    }
    host.order(&view.id, &binding.id, value)
}

/// The motion sensors of a zone and the zones below it: each data binding of category `motion`
/// of an enabled equipment, once per (device, key, equipment); at most `MAX_LISTEN_DEVICES`
/// (device, key) pairs.
fn resolve_sensors(host: &dyn Host, zone: &str) -> Vec<Sensor> {
    let mut sensors: Vec<Sensor> = Vec::new();
    for id in host.zone_equipment_ids(zone) {
        let Some(view) = host.equipment(&id) else {
            continue;
        };
        for binding in &view.data_bindings {
            if binding.category.as_deref() != Some("motion") {
                continue;
            }
            let (Some(device), Some(key)) = (&binding.device_id, &binding.key) else {
                continue;
            };
            let sensor = Sensor {
                device: device.clone(),
                key: key.clone(),
                equipment: view.id.clone(),
            };
            let pairs = sensors
                .iter()
                .filter(|s| !(s.device == sensor.device && s.key == sensor.key))
                .count();
            if !sensors.contains(&sensor) && pairs < MAX_LISTEN_DEVICES {
                sensors.push(sensor);
            }
        }
    }
    sensors
}

/// The first instant after `after` (milliseconds since 1970) at which the home's clock reads
/// `hour`:`minute`; `offset` gives the home's offset from UTC, in seconds east, at an instant (in
/// milliseconds). A day on which that time does not exist (the clock jumps over it) has its
/// timer fire at the instant the clock jumps; a day on which it occurs twice has it fire at the
/// first one only.
pub(super) fn next_at(
    hour: u32,
    minute: u32,
    after: u64,
    offset: &dyn Fn(u64) -> i64,
) -> Option<u64> {
    // Every step is checked: `after` comes from a script's timers, whatever it is, nothing panics.
    if hour >= 24 || minute >= 60 {
        return None;
    }
    let after = i64::try_from(after).ok()?;
    let off = |utc_seconds: i64| {
        offset(
            u64::try_from(utc_seconds.max(0))
                .unwrap_or(0)
                .saturating_mul(1000),
        )
    };
    let first_day = after
        .div_euclid(1000)
        .checked_add(off(after.div_euclid(1000)))?
        .div_euclid(86_400);
    let time_of_day = i64::from(hour) * 3600 + i64::from(minute) * 60;
    for day in first_day..first_day.checked_add(3)? {
        // The wall-clock seconds of that time on that day, as if it were UTC.
        let target = day.checked_mul(86_400)?.checked_add(time_of_day)?;
        let (before, later) = (
            off(target.checked_sub(86_400)?),
            off(target.checked_add(86_400)?),
        );
        let mut instants: Vec<i64> = Vec::new();
        for o in [before, later] {
            let utc = target.checked_sub(o)?;
            if off(utc) == target.checked_sub(utc)? {
                instants.push(utc);
            }
        }
        if instants.is_empty() {
            // The clock jumps over this time: it fires at the jump, the first minute after it.
            let (mut low, mut high) = (
                target.checked_sub(before.max(later))?,
                target.checked_sub(before.min(later))?,
            );
            if low > high {
                std::mem::swap(&mut low, &mut high);
            }
            let jumped_to = off(high);
            while low < high {
                let middle = low + (high - low) / 2;
                if off(middle) == jumped_to {
                    high = middle;
                } else {
                    low = middle + 1;
                }
            }
            instants.push(low);
        }
        let first = instants.into_iter().min()?.checked_mul(1000)?;
        if first > after {
            return u64::try_from(first).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{End, next_at, validate_end};
    use crate::settings::tz;

    fn end(json: &str) -> End {
        serde_json::from_str(json).unwrap()
    }

    const NO_TIMER: &str = r#""d":{"m":null,"a":[]}"#;

    #[test]
    fn the_end_of_a_call_is_checked_before_the_engine_keeps_any_of_it() {
        let ok = |json: String| {
            validate_end(&end(&json)).map_err(|e| e.replace("bad end of call: ", ""))
        };
        assert_eq!(ok(format!(r#"{{"s":"{{\"a\":1}}",{NO_TIMER}}}"#)), Ok(()));
        // A state that is not a JSON object, or over its bound.
        assert_eq!(
            ok(format!(r#"{{"s":"{{\"broken\":",{NO_TIMER}}}"#)),
            Err("the state is not a JSON object".to_string())
        );
        assert_eq!(
            ok(format!(r#"{{"s":"[1]",{NO_TIMER}}}"#)),
            Err("the state is not a JSON object".to_string())
        );
        let big = format!(
            r#"{{"s":"{{\"a\":\"{}\"}}",{NO_TIMER}}}"#,
            "x".repeat(100_000)
        );
        assert_eq!(ok(big), Err("the state is over 512 bytes".to_string()));
        // 300 timers, a time of day that does not exist, instants nobody can read.
        let timers = vec!["[1,2,3]"; 300].join(",");
        assert_eq!(
            ok(format!(r#"{{"d":{{"m":null,"a":[{timers}]}}}}"#)),
            Err("too many timers".to_string())
        );
        for bad in [
            r#"[[24,0,1]]"#,
            r#"[[0,60,1]]"#,
            r#"[[23,59,9223372036854000000]]"#,
            r#"[[1,1,-5]]"#,
        ] {
            assert_eq!(
                ok(format!(r#"{{"d":{{"m":null,"a":{bad}}}}}"#)),
                Err("a time of day is out of range".to_string()),
                "{bad}"
            );
        }
        assert_eq!(
            ok(r#"{"d":{"m":1e300,"a":[]}}"#.to_string()),
            Err("a timer's time is out of range".to_string())
        );
        // Log lines: 21 are the most (20 and the one that says some were dropped).
        let lines = |n: usize| {
            format!(
                r#"{{"g":[{}],{NO_TIMER}}}"#,
                vec![r#"[0,"x"]"#; n].join(",")
            )
        };
        assert_eq!(ok(lines(21)), Ok(()));
        assert_eq!(ok(lines(22)), Err("too many log lines".to_string()));
        // An alias is at most 64 bytes.
        let alias = |n: usize| {
            format!(
                r#"{{"l":{{"e":[["id","{}"]],"z":false,"m":false}},{NO_TIMER}}}"#,
                "a".repeat(n)
            )
        };
        assert_eq!(ok(alias(64)), Ok(()));
        assert_eq!(ok(alias(65)), Err("an alias is too long".to_string()));
    }

    #[test]
    fn a_time_of_day_after_any_instant_never_overflows() {
        let offset = |_: u64| 3600;
        for after in [
            u64::MAX,
            i64::MAX as u64,
            9_223_372_036_854_000_000,
            9_007_199_254_740_992,
        ] {
            // Some or None, never a panic.
            let _ = next_at(23, 59, after, &offset);
            let _ = next_at(0, 0, after, &offset);
        }
        assert_eq!(next_at(24, 0, 0, &offset), None);
    }

    /// The next instant `hour`:`minute` reads in `zone`, after `after` (milliseconds since 1970).
    fn next(zone: &str, hour: u32, minute: u32, after: u64) -> Option<u64> {
        let zone = tz::find(zone).unwrap();
        next_at(hour, minute, after, &|utc_ms| {
            zone.offset_at(i64::try_from(utc_ms).unwrap())
        })
    }

    // 2027-03-27T12:00:00Z, the day before Europe's clocks go forward (at 01:00Z on the 28th).
    const BEFORE_SPRING: u64 = 1_806_148_800_000;
    const SPRING_JUMP: u64 = 1_806_195_600_000;
    // 2026-10-24T12:00:00Z, the day before they go back (at 01:00Z on the 25th).
    const BEFORE_AUTUMN: u64 = 1_792_843_200_000;

    #[test]
    fn a_time_of_day_is_read_in_the_homes_zone() {
        // Paris is an hour ahead of UTC in winter: 07:00 there is 06:00Z.
        let after = 1_795_651_200_000; // 2026-11-26T00:00:00Z
        assert_eq!(
            next("Europe/Paris", 7, 0, after),
            Some(after + 6 * 3_600_000)
        );
        assert_eq!(next("UTC", 7, 0, after), Some(after + 7 * 3_600_000));
        // The instant itself is not "after": the next one is the next day.
        let at = after + 7 * 3_600_000;
        assert_eq!(next("UTC", 7, 0, at), Some(at + 24 * 3_600_000));
    }

    #[test]
    fn a_time_that_does_not_exist_fires_at_the_jump_on_the_spring_day_only() {
        // 02:30 does not exist on 2027-03-28 in Paris: the timer fires at the jump (01:00Z, when
        // the clock reads 03:00, the first minute after the missing hour).
        assert_eq!(
            next("Europe/Paris", 2, 30, BEFORE_SPRING),
            Some(SPRING_JUMP)
        );
        // After it fired, the next one is the next day's 02:30 (CEST, 00:30Z).
        assert_eq!(
            next("Europe/Paris", 2, 30, SPRING_JUMP),
            Some(1_806_280_200_000)
        );
    }

    #[test]
    fn a_time_that_occurs_twice_fires_once_on_the_autumn_day() {
        // 02:30 reads twice on 2026-10-25 in Paris (00:30Z in CEST, 01:30Z in CET): the first one.
        let first = 1_792_888_200_000;
        assert_eq!(next("Europe/Paris", 2, 30, BEFORE_AUTUMN), Some(first));
        // After the first, not the second (01:30Z): the next day's, which is 01:30Z in CET.
        assert_eq!(next("Europe/Paris", 2, 30, first), Some(1_792_978_200_000));
    }

    #[test]
    fn a_zone_without_daylight_saving_has_one_instant_a_day() {
        let after = BEFORE_SPRING;
        let day = 24 * 3_600_000;
        let one = next("Asia/Tokyo", 9, 0, after).unwrap();
        assert_eq!(next("Asia/Tokyo", 9, 0, one), Some(one + day));
    }
}
