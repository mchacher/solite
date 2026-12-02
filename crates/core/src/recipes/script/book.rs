//! The book of one script instance (spec 088): what the shim used to keep inside the recipe's
//! context for each instance, kept in Rust instead: the handlers of `on`, `onZone` and
//! `onMotionReport`, the timers, and the state text. The compiled shim cannot be shared between
//! the contexts of two recipes; Rust code lives once in flash. The book holds no JavaScript value:
//! a callback lives in the context under an integer id, and the book holds only that id.
//!
//! Every collection has a bound, written next to it; `heap_bytes` sums what the book holds, for the
//! memory measures.

use solite_recipe_sdk::bounds::{MAX_LISTEN_EQUIPMENTS, MAX_STATE_BYTES};

use super::limits::{MAX_ALIAS_BYTES, MAX_ALIAS_TOTAL_BYTES, MAX_HANDLERS, MAX_TIMERS};
use super::slots::SlotIds;

/// A refusal of a call of the script API: the text of the JavaScript `Error` it throws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Error(String),
}

impl Refusal {
    fn error(text: impl Into<String>) -> Refusal {
        Refusal::Error(text.into())
    }
}

/// What a script listens to: (equipment id, alias) pairs, the zone, the motion reports.
pub type Listen = (Vec<(String, String)>, bool, bool);

/// The zone data a script may listen to, in the order `onZone` names them.
pub const ZONE_ALIASES: [&str; 3] = ["motion", "luminosity", "motionSensors"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `on(slot, alias, fn)`: `slot` is the index of the equipment slot, the alias is in the text.
    Equipment,
    /// `onZone(alias, fn)`: `slot` is the index in `ZONE_ALIASES`.
    Zone,
    /// `onMotionReport(fn)`.
    Motion,
}

/// One handler, 6 bytes: at most `MAX_HANDLERS` per instance.
#[derive(Debug)]
struct Handler {
    kind: Kind,
    slot: u8,
    alias_len: u8,
    /// The callback's id in the context: negative, so that it never meets a timer's (at most
    /// `MAX_HANDLERS` are ever added: no handler is removed).
    fn_id: i8,
    alias_at: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerKind {
    After,
    Every,
    At,
}

/// What `after`, `every` and `at` ask for. Due times are milliseconds on the monotonic clock and
/// never overflow (saturating sums): the end of a call refuses one past 2^53.
#[derive(Debug, Clone, Copy)]
pub enum NewTimer {
    After {
        due: u64,
    },
    Every {
        due: u64,
        period: u64,
    },
    /// A time of day; `last` is the wall time it was set (none while the clock is not set).
    At {
        hour: u8,
        minute: u8,
        last: Option<u64>,
    },
}

/// A timer, 24 bytes, at most `MAX_TIMERS` per instance. `due` is the monotonic due time, and for
/// a time of day the wall time it last fired (`NEVER` until the clock was set).
#[derive(Debug, Clone)]
struct Timer {
    id: u32,
    kind: TimerKind,
    hour: u8,
    minute: u8,
    due: u64,
    period: u64,
}

const NEVER: u64 = u64::MAX;

/// The bookkeeping of one instance.
#[derive(Debug)]
pub struct Book {
    generation: u32,
    /// At most `MAX_HANDLERS`.
    handlers: Vec<Handler>,
    /// The aliases of the equipment handlers, one after the other: at most 32 of 64 bytes.
    aliases: String,
    /// At most `MAX_TIMERS`.
    timers: Vec<Timer>,
    next_timer: u32,
    next_handler: u8,
    /// The state as the shim wrote it: `{"key":value,...}` before `wf_json`, keys in the order
    /// they were first set, at most `MAX_STATE_BYTES` bytes.
    state: String,
    /// What the engine keeps and serves is `wf_json` of `state`; the last one it was given is
    /// known by its hash (FNV-1a, 64 bits), not kept: the book holds one copy of the state.
    sent: Option<u64>,
    /// The listen set has to be sent again.
    dirty: bool,
}

impl Book {
    pub fn new(generation: u32) -> Book {
        Book {
            generation,
            handlers: Vec::new(),
            aliases: String::new(),
            timers: Vec::new(),
            next_timer: 0,
            next_handler: 0,
            state: "{}".to_string(),
            sent: None,
            dirty: true,
        }
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// The bytes the book holds: itself and its collections' capacities, for the memory measures.
    #[doc(hidden)]
    pub fn heap_bytes(&self) -> usize {
        std::mem::size_of::<Book>()
            + self.handlers.capacity() * std::mem::size_of::<Handler>()
            + self.aliases.capacity()
            + self.timers.capacity() * std::mem::size_of::<Timer>()
            + self.state.capacity()
    }

    // ---- Handlers ----

    fn alias(&self, h: &Handler) -> &str {
        let at = usize::from(h.alias_at);
        &self.aliases[at..at + usize::from(h.alias_len)]
    }

    /// The (equipment id, alias) pairs the equipment handlers listen to, each once, in the order
    /// the handlers were added.
    fn pairs<'a>(&'a self, slots: &'a [SlotIds]) -> Vec<(&'a str, &'a str)> {
        let mut pairs: Vec<(&str, &str)> = Vec::new();
        for h in &self.handlers {
            if h.kind != Kind::Equipment {
                continue;
            }
            let alias = self.alias(h);
            if let Some(slot) = slots.get(usize::from(h.slot)) {
                for id in &slot.ids {
                    if !pairs.iter().any(|(i, a)| *i == id && *a == alias) {
                        pairs.push((id, alias));
                    }
                }
            }
        }
        pairs
    }

    fn room_for_handler(&self) -> Result<(), Refusal> {
        if self.handlers.len() >= MAX_HANDLERS {
            return Err(Refusal::error(format!(
                "Too many handlers (at most {MAX_HANDLERS})"
            )));
        }
        Ok(())
    }

    fn push(&mut self, kind: Kind, slot: u8, alias: &str) -> i32 {
        self.next_handler += 1;
        let fn_id = -(self.next_handler as i8);
        // An alias is kept once per instance: a handler holds where it is, not a copy. The text
        // grows by exactly what is added (a growth by doubling would pass its bound).
        let known = self
            .handlers
            .iter()
            .find(|h| h.kind == Kind::Equipment && self.alias(h) == alias)
            .map(|h| h.alias_at);
        let alias_at = known.unwrap_or_else(|| {
            let at = self.aliases.len() as u16;
            self.aliases.reserve_exact(alias.len());
            self.aliases.push_str(alias);
            at
        });
        self.handlers.push(Handler {
            kind,
            slot,
            alias_len: alias.len() as u8,
            alias_at,
            fn_id,
        });
        self.dirty = true;
        i32::from(fn_id)
    }

    /// `on(slot, alias, fn)` after the slot and the function were checked. `slots` is the
    /// instance's table, `slot` the index of the equipment slot.
    pub fn add_equipment(
        &mut self,
        slot: u8,
        alias: &str,
        slots: &[SlotIds],
    ) -> Result<i32, Refusal> {
        if alias.len() > MAX_ALIAS_BYTES {
            return Err(Refusal::error(format!(
                "on: the alias is over {MAX_ALIAS_BYTES} bytes"
            )));
        }
        let ids = slots.get(usize::from(slot)).map_or(&[][..], |s| &s.ids[..]);
        let pairs = self.pairs(slots);
        let fresh = ids
            .iter()
            .filter(|id| !pairs.iter().any(|(i, a)| *i == id.as_str() && *a == alias))
            .count();
        if pairs.len() + fresh > MAX_LISTEN_EQUIPMENTS {
            return Err(Refusal::error(format!(
                "Too many listened equipments (at most {MAX_LISTEN_EQUIPMENTS})"
            )));
        }
        self.room_for_handler()?;
        let known = self
            .handlers
            .iter()
            .any(|h| h.kind == Kind::Equipment && self.alias(h) == alias);
        if !known && self.aliases.len() + alias.len() > MAX_ALIAS_TOTAL_BYTES {
            return Err(Refusal::error(format!(
                "Too many alias bytes (at most {MAX_ALIAS_TOTAL_BYTES})"
            )));
        }
        Ok(self.push(Kind::Equipment, slot, alias))
    }

    /// `onZone`, `alias` an index of `ZONE_ALIASES`.
    pub fn add_zone(&mut self, alias: u8) -> Result<i32, Refusal> {
        self.room_for_handler()?;
        Ok(self.push(Kind::Zone, alias, ""))
    }

    pub fn add_motion(&mut self) -> Result<i32, Refusal> {
        self.room_for_handler()?;
        Ok(self.push(Kind::Motion, 0, ""))
    }

    /// The callbacks an equipment event calls, in the order they were added: the alias equal and
    /// the equipment among the slot's current ids.
    pub fn equipment_callbacks(&self, alias: &str, equipment: &str, slots: &[SlotIds]) -> Vec<i32> {
        self.handlers
            .iter()
            .filter(|h| {
                h.kind == Kind::Equipment
                    && self.alias(h) == alias
                    && slots
                        .get(usize::from(h.slot))
                        .is_some_and(|s| s.ids.iter().any(|id| id == equipment))
            })
            .map(|h| i32::from(h.fn_id))
            .collect()
    }

    /// The zone handlers: (index in `ZONE_ALIASES`, callback).
    pub fn zone_callbacks(&self) -> Vec<(u8, i32)> {
        self.handlers
            .iter()
            .filter(|h| h.kind == Kind::Zone)
            .map(|h| (h.slot, i32::from(h.fn_id)))
            .collect()
    }

    pub fn motion_callbacks(&self) -> Vec<i32> {
        self.handlers
            .iter()
            .filter(|h| h.kind == Kind::Motion)
            .map(|h| i32::from(h.fn_id))
            .collect()
    }

    /// The listen set to send (once, when it changed): the equipments and aliases, whether the
    /// zone is listened to, whether motion reports are.
    pub fn listen(&mut self, slots: &[SlotIds]) -> Option<Listen> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        let equipments = self
            .pairs(slots)
            .into_iter()
            .map(|(id, alias)| (id.to_string(), alias.to_string()))
            .collect();
        let zone = self.handlers.iter().any(|h| h.kind == Kind::Zone);
        let motion = self.handlers.iter().any(|h| h.kind == Kind::Motion);
        Some((equipments, zone, motion))
    }

    /// The slots changed (`refresh`): a handler keeps its slot by name (an index moves when a list
    /// slot that held no equipment is left out), and the listen set is sent again.
    pub fn refreshed(&mut self, old: &[SlotIds], new: &[SlotIds]) {
        for h in &mut self.handlers {
            if h.kind != Kind::Equipment {
                continue;
            }
            h.slot = old
                .get(usize::from(h.slot))
                .and_then(|o| new.iter().position(|n| n.name == o.name))
                .map_or(u8::MAX, |i| i as u8);
        }
        self.dirty = true;
    }

    // ---- Timers ----

    pub fn add_timer(&mut self, timer: NewTimer) -> Result<u32, Refusal> {
        if self.timers.len() >= MAX_TIMERS {
            return Err(Refusal::error(format!(
                "Too many timers (at most {MAX_TIMERS})"
            )));
        }
        // The id is a number a script holds: it stays a whole number a script can read.
        let id = match self.next_timer.checked_add(1) {
            Some(id) if i32::try_from(id).is_ok() => id,
            _ => {
                return Err(Refusal::error(format!(
                    "Too many timers (at most {MAX_TIMERS})"
                )));
            }
        };
        self.next_timer = id;
        let timer = match timer {
            NewTimer::After { due } => Timer {
                id,
                kind: TimerKind::After,
                hour: 0,
                minute: 0,
                due,
                period: 0,
            },
            NewTimer::Every { due, period } => Timer {
                id,
                kind: TimerKind::Every,
                hour: 0,
                minute: 0,
                due,
                period,
            },
            NewTimer::At { hour, minute, last } => Timer {
                id,
                kind: TimerKind::At,
                hour,
                minute,
                due: last.unwrap_or(NEVER),
                period: 0,
            },
        };
        self.timers.push(timer);
        Ok(id)
    }

    /// `cancel(id)`: true when a timer had exactly that id (a number that is a whole id).
    pub fn cancel(&mut self, id: f64) -> bool {
        match self.timers.iter().position(|t| f64::from(t.id) == id) {
            Some(i) => {
                self.timers.remove(i);
                true
            }
            None => false,
        }
    }

    pub fn timer_ids(&self) -> Vec<u32> {
        self.timers.iter().map(|t| t.id).collect()
    }

    /// The first call with the clock set gives the `at` timers that did not have one their start.
    pub fn begin(&mut self, set: bool, wall: u64) {
        if set {
            for t in &mut self.timers {
                if t.kind == TimerKind::At && t.due == NEVER {
                    t.due = wall;
                }
            }
        }
    }

    /// Whether the timer with this id fires now, and what that does to it. `None`: it is gone (an
    /// earlier callback of the same tick cancelled it) or not due. `Some(drop)`: it fires; `drop`
    /// is true for an `after`, which is removed. `offset` is the home's offset from UTC.
    pub fn fire(
        &mut self,
        id: u32,
        mono: u64,
        wall: u64,
        offset: &dyn Fn(u64) -> i64,
    ) -> Option<bool> {
        let i = self.timers.iter().position(|t| t.id == id)?;
        let t = &mut self.timers[i];
        match t.kind {
            TimerKind::At => {
                if t.due == NEVER {
                    return None;
                }
                let next =
                    super::runtime::next_at(u32::from(t.hour), u32::from(t.minute), t.due, offset)?;
                if wall < next {
                    return None;
                }
                t.due = wall;
                Some(false)
            }
            TimerKind::After => {
                if mono < t.due {
                    return None;
                }
                self.timers.remove(i);
                Some(true)
            }
            TimerKind::Every => {
                if mono < t.due {
                    return None;
                }
                t.due = t.due.saturating_add(t.period);
                if t.due <= mono {
                    t.due = mono.saturating_add(t.period);
                }
                Some(false)
            }
        }
    }

    /// The nearest monotonic due time.
    pub fn next_mono(&self) -> Option<u64> {
        self.timers
            .iter()
            .filter(|t| t.kind != TimerKind::At)
            .map(|t| t.due)
            .min()
    }

    /// The times of day: (hour, minute, the wall time they last fired).
    pub fn at_timers(&self) -> Vec<(u32, u32, Option<u64>)> {
        self.timers
            .iter()
            .filter(|t| t.kind == TimerKind::At)
            .map(|t| {
                (
                    u32::from(t.hour),
                    u32::from(t.minute),
                    (t.due != NEVER).then_some(t.due),
                )
            })
            .collect()
    }

    // ---- State ----

    /// The length the state text would have after a `state.set` of `value` under `key`.
    fn state_len_after(&self, key: &str, value: &str) -> usize {
        match find(&self.state, key) {
            Some(span) => self.state.len() - (span.end - span.value) + value.len(),
            None => {
                let joint = usize::from(self.state != "{}");
                self.state.len() + joint + key.len() + 1 + value.len()
            }
        }
    }

    /// Whether a `state.set` of `value` under `key` stays within `MAX_STATE_BYTES`: the refusal it
    /// would make, without touching the text (the engine asks it before it asks for room).
    pub fn state_fits(&self, key: &str, value: &str) -> Result<(), Refusal> {
        if self.state_len_after(key, value) > MAX_STATE_BYTES {
            return Err(Refusal::error(format!(
                "state is over {MAX_STATE_BYTES} bytes"
            )));
        }
        Ok(())
    }

    /// `state.set`: `key` and `value` are JSON texts (the key a JSON string). A set that would pass
    /// `MAX_STATE_BYTES` is refused before the text is touched.
    pub fn state_set(&mut self, key: &str, value: &str) -> Result<(), Refusal> {
        self.state_fits(key, value)?;
        match find(&self.state, key) {
            Some(span) => {
                // Exactly the room it needs (a growth by doubling would pass the bound).
                let old = span.end - span.value;
                self.state.reserve_exact(value.len().saturating_sub(old));
                self.state.replace_range(span.value..span.end, value);
            }
            None => {
                let joint = usize::from(self.state != "{}");
                let len = self.state_len_after(key, value);
                self.state.reserve_exact(len - self.state.len());
                self.state.pop();
                if joint == 1 {
                    self.state.push(',');
                }
                self.state.push_str(key);
                self.state.push(':');
                self.state.push_str(value);
                self.state.push('}');
            }
        }
        Ok(())
    }

    /// The JSON text of the value under `key` (a JSON string).
    pub fn state_get(&self, key: &str) -> Option<&str> {
        find(&self.state, key).map(|s| &self.state[s.value..s.end])
    }

    pub fn state_delete(&mut self, key: &str) -> bool {
        let Some(span) = find(&self.state, key) else {
            return false;
        };
        let bytes = self.state.as_bytes();
        let (mut from, mut to) = (span.key, span.end);
        if bytes.get(to) == Some(&b',') {
            to += 1;
        } else if from > 1 && bytes[from - 1] == b',' {
            from -= 1;
        }
        self.state.replace_range(from..to, "");
        true
    }

    /// The state kept across a restart (spec 066): pairs of (key as a JSON string, value as JSON),
    /// in the order the keys have.
    pub fn state_restore(&mut self, pairs: &[(String, String)]) {
        let mut text = String::with_capacity(
            2 + pairs
                .iter()
                .map(|(k, v)| k.len() + v.len() + 2)
                .sum::<usize>(),
        );
        text.push('{');
        for (i, (key, value)) in pairs.iter().enumerate() {
            if i > 0 {
                text.push(',');
            }
            text.push_str(key);
            text.push(':');
            text.push_str(value);
        }
        text.push('}');
        text.shrink_to_fit();
        self.state = text;
    }

    /// The state to serve when it differs from the one the engine was last given.
    pub fn state_changed(&mut self) -> Option<String> {
        let served = wf_json(&self.state);
        let hash = fnv(served.as_bytes());
        if self.sent == Some(hash) {
            return None;
        }
        self.sent = Some(hash);
        Some(served)
    }

    /// The state last handed out was not kept by the engine (its call failed): the next
    /// `state_changed` gives it again.
    pub fn unsend(&mut self) {
        self.sent = None;
    }

    /// The state as the recipe serves it (`Recipe::state`).
    pub fn served(&self) -> String {
        wf_json(&self.state)
    }
}

/// FNV-1a, 64 bits.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

struct Span {
    /// Start of the key's literal.
    key: usize,
    /// The value's text.
    value: usize,
    end: usize,
}

/// The end (one past the closing quote) of the JSON string that starts at `at`.
fn string_end(bytes: &[u8], at: usize) -> usize {
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len()
}

/// The end of the JSON value that starts at `at`: the `,` or `}` that follows it at its own level.
fn value_end(bytes: &[u8], at: usize) -> usize {
    let mut depth = 0usize;
    let mut i = at;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i = string_end(bytes, i);
                continue;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                if depth == 0 {
                    return i;
                }
                depth -= 1;
            }
            b',' if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

/// The top-level key `key` (a JSON string) of the object text; nested look-alikes and escaped
/// quotes are skipped by reading the text as JSON.
fn find(text: &str, key: &str) -> Option<Span> {
    let bytes = text.as_bytes();
    let mut i = 1;
    while i < bytes.len() && bytes[i] == b'"' {
        let key_end = string_end(bytes, i);
        let value = (key_end + 1).min(bytes.len());
        let end = value_end(bytes, value);
        if &text[i..key_end] == key {
            return Some(Span { key: i, value, end });
        }
        i = end + 1;
    }
    None
}

/// The text the engine will parse as JSON cannot hold half of a surrogate pair (serde refuses it):
/// a lone half, which `JSON.stringify` writes as an escape (`\ud800`, a valid pair is never
/// escaped), becomes U+FFFD. The escape and its replacement are both 6 bytes: the length is the
/// same.
pub fn wf_json(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    let mut i = 0;
    while let Some(found) = text[i..].find('\\') {
        let at = i + found;
        let lone = bytes.get(at + 1) == Some(&b'u')
            && bytes.get(at + 2) == Some(&b'd')
            && bytes
                .get(at + 3)
                .is_some_and(|c| matches!(c, b'8'..=b'9' | b'a'..=b'f'));
        if lone && at + 6 <= bytes.len() {
            out.push_str(&text[from..at]);
            out.push_str("\\ufffd");
            i = at + 6;
            from = i;
        } else {
            i = at + 2;
        }
        if i >= text.len() {
            break;
        }
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Book {
        Book::new(1)
    }

    fn ids(list: &[&str]) -> Vec<SlotIds> {
        vec![SlotIds {
            name: "lights".into(),
            kind: super::super::slots::SlotKind::Equipment,
            list: true,
            ids: list.iter().map(|s| s.to_string()).collect(),
        }]
    }

    #[test]
    fn the_state_is_one_text_with_keys_in_the_order_first_set() {
        let mut b = book();
        b.state_set("\"a\"", "1").unwrap();
        b.state_set("\"b\"", "{\"n\":[1,2]}").unwrap();
        b.state_set("\"c\"", "\"x\"").unwrap();
        b.state_set("\"a\"", "\"again\"").unwrap();
        assert_eq!(b.state, r#"{"a":"again","b":{"n":[1,2]},"c":"x"}"#);
        assert!(b.state_delete("\"b\""));
        assert!(!b.state_delete("\"b\""));
        b.state_set("\"b\"", "null").unwrap();
        assert_eq!(b.state, r#"{"a":"again","c":"x","b":null}"#);
        assert!(b.state_delete("\"b\""));
        assert!(b.state_delete("\"a\""));
        assert!(b.state_delete("\"c\""));
        assert_eq!(b.state, "{}");
    }

    #[test]
    fn the_scanner_reads_top_level_keys_only() {
        let mut b = book();
        b.state_restore(&[
            ("\"a\"".into(), r#"{"k":1}"#.into()),
            ("\"k\"".into(), r#""\"k\":2""#.into()),
            (r#""a\"b""#.into(), "3".into()),
        ]);
        assert_eq!(b.state_get("\"k\""), Some(r#""\"k\":2""#));
        assert_eq!(b.state_get("\"a\""), Some(r#"{"k":1}"#));
        assert_eq!(b.state_get(r#""a\"b""#), Some("3"));
        assert_eq!(b.state_get("\"b\""), None);
        b.state_set("\"k\"", "7").unwrap();
        assert_eq!(b.state, r#"{"a":{"k":1},"k":7,"a\"b":3}"#);
        assert!(b.state_delete(r#""a\"b""#));
        assert_eq!(b.state, r#"{"a":{"k":1},"k":7}"#);
    }

    #[test]
    fn the_state_stops_at_512_bytes_and_a_refused_set_leaves_the_text() {
        for (total, kept) in [(511usize, true), (512, true), (513, false)] {
            let mut b = book();
            let value = format!("\"{}\"", "x".repeat(total - 8));
            assert_eq!(b.state_set("\"k\"", &value).is_ok(), kept, "{total}");
        }
        let mut b = book();
        b.state_set("\"a\"", &format!("\"{}\"", "x".repeat(480)))
            .unwrap();
        let (before, capacity) = (b.state.clone(), b.heap_bytes());
        let refused = b.state_set("\"b\"", &format!("\"{}\"", "y".repeat(100)));
        assert_eq!(
            refused,
            Err(Refusal::Error("state is over 512 bytes".to_string()))
        );
        assert_eq!(b.state, before);
        assert_eq!(b.heap_bytes(), capacity);
    }

    /// What each operation that can grow the book adds to `heap_bytes`, through every doubling its
    /// bound allows (spec 098, R7): never more than `MAX_BOOK_STEP`, the room asked before it.
    #[test]
    fn no_growing_operation_grows_the_book_by_more_than_the_step_it_asks_room_for() {
        use super::super::limits::MAX_BOOK_STEP;
        let slots = ids(&["e1", "e2"]);
        let step = |b: &Book, before: usize, what: &str| {
            let grown = b.heap_bytes().saturating_sub(before);
            assert!(
                grown <= MAX_BOOK_STEP,
                "{what} grew the book by {grown} bytes"
            );
        };
        // Handlers: zone, motion and equipment ones, up to the 32.
        let mut b = book();
        for n in 0..MAX_HANDLERS {
            let before = b.heap_bytes();
            let added = match n % 3 {
                0 => b.add_zone((n % 4) as u8).map(|_| ()),
                1 => b.add_motion().map(|_| ()),
                // A new alias each time (up to its 512 bytes in all), the longest allowed.
                _ => b
                    .add_equipment(
                        0,
                        &format!("{n:02}{}", "a".repeat(MAX_ALIAS_BYTES - 2)),
                        &slots,
                    )
                    .map(|_| ()),
            };
            step(&b, before, &format!("handler {n} ({added:?})"));
        }
        // Timers: every kind, up to the 16.
        let mut b = book();
        for n in 0..MAX_TIMERS {
            let before = b.heap_bytes();
            let timer = match n % 3 {
                0 => NewTimer::After { due: 1000 },
                1 => NewTimer::Every {
                    due: 1000,
                    period: 1000,
                },
                _ => NewTimer::At {
                    hour: 7,
                    minute: 30,
                    last: None,
                },
            };
            b.add_timer(timer).unwrap();
            step(&b, before, &format!("timer {n}"));
        }
        // The state: keys one after the other up to its 512 bytes, then a value that grows.
        let mut b = book();
        for n in 0..40 {
            let before = b.heap_bytes();
            let _ = b.state_set(&format!("\"k{n}\""), "\"0123456789\"");
            step(&b, before, &format!("state key {n}"));
        }
        let before = b.heap_bytes();
        let _ = b.state_set("\"k0\"", &format!("\"{}\"", "z".repeat(200)));
        step(&b, before, "a longer value");
        // A restored state (a start's): at most the bound.
        let mut b = book();
        let before = b.heap_bytes();
        b.state_restore(&[("\"k\"".to_string(), format!("\"{}\"", "r".repeat(480)))]);
        step(&b, before, "a restored state");
    }

    #[test]
    fn a_lone_surrogate_escape_becomes_the_replacement_character() {
        assert_eq!(wf_json(r#"{"a":"\ud800"}"#), r#"{"a":"\ufffd"}"#);
        assert_eq!(wf_json(r#""\udfff""#), r#""\ufffd""#);
        assert_eq!(wf_json(r#""\\ud800""#), r#""\\ud800""#);
        assert_eq!(wf_json("\"\u{1F600}\""), "\"\u{1F600}\"");
        assert_eq!(wf_json(r#""\u00e9""#), r#""\u00e9""#);
        let text = r#"{"k":"\ud800\udc00"}"#;
        assert_eq!(wf_json(text).len(), text.len());
    }

    #[test]
    fn sixteen_timers_and_not_a_seventeenth() {
        let mut b = book();
        let timer = NewTimer::After { due: 1000 };
        for n in 1..=16 {
            assert_eq!(b.add_timer(timer), Ok(n));
        }
        assert_eq!(
            b.add_timer(timer),
            Err(Refusal::Error("Too many timers (at most 16)".to_string()))
        );
        assert_eq!(b.timer_ids().len(), 16);
        // A refusal does not use an id.
        assert!(b.cancel(3.0));
        assert_eq!(b.add_timer(timer), Ok(17));
    }

    #[test]
    fn a_due_time_never_overflows_and_every_catches_up_once() {
        let mut b = book();
        let after = NewTimer::After {
            due: 5000u64.saturating_add(u64::MAX),
        };
        b.add_timer(after).unwrap();
        assert_eq!(b.next_mono(), Some(u64::MAX));
        let every = NewTimer::Every {
            due: 1000,
            period: 1000,
        };
        let mut c = book();
        let id = c.add_timer(every).unwrap();
        assert_eq!(c.fire(id, 5500, 0, &|_| 0), Some(false));
        assert_eq!(c.next_mono(), Some(6500));
        assert_eq!(c.fire(id, 6000, 0, &|_| 0), None);
    }

    #[test]
    fn cancel_is_strict_about_the_id() {
        let mut b = book();
        let id = b.add_timer(NewTimer::After { due: 1 }).unwrap();
        assert_eq!(id, 1);
        assert!(!b.cancel(1.5));
        assert!(!b.cancel(f64::NAN));
        assert!(b.cancel(1.0));
        assert!(!b.cancel(1.0));
    }

    #[test]
    fn an_at_timer_waits_for_the_clock_and_fires_at_the_next_time_of_day() {
        let mut b = book();
        let id = b
            .add_timer(NewTimer::At {
                hour: 7,
                minute: 30,
                last: None,
            })
            .unwrap();
        // Not fired while it has no start (the clock was not set).
        assert_eq!(b.fire(id, 0, 1_795_252_323_120, &|_| 0), None);
        b.begin(false, 5);
        assert_eq!(b.at_timers(), vec![(7, 30, None)]);
        // 2026-11-21T09:12:03Z, the first call with the clock set.
        let t0 = 1_795_252_323_120;
        b.begin(true, t0);
        assert_eq!(b.at_timers(), vec![(7, 30, Some(t0))]);
        assert_eq!(b.fire(id, 0, t0 + 3_600_000, &|_| 0), None);
        let next_day = t0 + 23 * 3_600_000;
        assert_eq!(b.fire(id, 0, next_day, &|_| 0), Some(false));
        assert_eq!(b.at_timers(), vec![(7, 30, Some(next_day))]);
    }

    #[test]
    fn handlers_listen_for_pairs_and_the_bounds_hold() {
        let slots = ids(&["e1", "e2"]);
        let mut b = book();
        for n in 0..16 {
            b.add_equipment(0, &format!("a{n}"), &slots).unwrap();
        }
        // 32 pairs: the next alias would be the 33rd and the 34th.
        assert_eq!(
            b.add_equipment(0, "more", &slots),
            Err(Refusal::Error(
                "Too many listened equipments (at most 32)".to_string()
            ))
        );
        // The same alias again is no new pair, but it is a new handler.
        assert!(b.add_equipment(0, "a0", &slots).is_ok());
        assert_eq!(b.equipment_callbacks("a0", "e2", &slots).len(), 2);
        assert!(b.equipment_callbacks("a0", "other", &slots).is_empty());
        let (equipments, zone, motion) = b.listen(&slots).unwrap();
        assert_eq!(equipments.len(), 32);
        assert_eq!(equipments[0], ("e1".to_string(), "a0".to_string()));
        assert!(!zone && !motion);
        assert!(b.listen(&slots).is_none());
        b.refreshed(&slots, &ids(&["e1"]));
        assert!(b.listen(&ids(&["e1"])).is_some());
    }

    #[test]
    fn the_33rd_handler_is_refused_whatever_its_kind() {
        let slots = ids(&["e1"]);
        let mut b = book();
        for n in 0..32 {
            match n % 3 {
                0 => b.add_equipment(0, "state", &slots).map(|_| ()),
                1 => b.add_zone(0).map(|_| ()),
                _ => b.add_motion().map(|_| ()),
            }
            .unwrap();
        }
        let refused = Refusal::Error("Too many handlers (at most 32)".to_string());
        assert_eq!(b.add_motion(), Err(refused.clone()));
        assert_eq!(b.add_zone(1), Err(refused.clone()));
        assert_eq!(b.add_equipment(0, "state", &slots), Err(refused));
        assert_eq!(b.zone_callbacks().len(), 11);
        assert_eq!(b.motion_callbacks().len(), 10);
        let (_, zone, motion) = b.listen(&slots).unwrap();
        assert!(zone && motion);
    }

    #[test]
    fn the_state_to_serve_is_sent_once_when_it_changed() {
        let mut b = book();
        assert_eq!(b.state_changed(), Some("{}".to_string()));
        assert_eq!(b.state_changed(), None);
        b.state_set("\"a\"", "1").unwrap();
        b.state_set("\"a\"", "1").unwrap();
        assert_eq!(b.state_changed(), Some(r#"{"a":1}"#.to_string()));
        assert_eq!(b.state_changed(), None);
        b.state_set("\"a\"", "\"\\ud800\"").unwrap();
        assert_eq!(b.state_changed(), Some(r#"{"a":"\ufffd"}"#.to_string()));
    }

    #[test]
    fn the_books_memory_never_passes_its_bound_whatever_order_it_grew_in() {
        // The worst case: 32 distinct aliases of 64 bytes, 16 timers, a state of 512 bytes.
        let slots = ids(&["e1"]);
        let bound = std::mem::size_of::<Book>() + 32 * 6 + 512 + 16 * 24 + 512;
        let mut b = book();
        // A first alias of 63 bytes then 7 of 64 (511 bytes): growth by doubling would hold 1,024.
        b.add_equipment(0, &"a".repeat(63), &slots).unwrap();
        for n in 1..8 {
            b.add_equipment(0, &format!("{n:02}{}", "x".repeat(62)), &slots)
                .unwrap();
        }
        // One byte left: a ninth alias of 64 is refused, a handler on a known alias is not.
        assert_eq!(
            b.add_equipment(0, &"z".repeat(64), &slots),
            Err(Refusal::Error(
                "Too many alias bytes (at most 512)".to_string()
            ))
        );
        for _ in 8..32 {
            b.add_equipment(0, &"a".repeat(63), &slots).unwrap();
        }
        assert!(b.add_equipment(0, &"a".repeat(63), &slots).is_err());
        // A state of 300 bytes replaced by one of 500, then the rest.
        b.state_set("\"k\"", &format!("\"{}\"", "x".repeat(292)))
            .unwrap();
        b.state_set("\"k\"", &format!("\"{}\"", "y".repeat(492)))
            .unwrap();
        for _ in 0..16 {
            b.add_timer(NewTimer::After { due: 1 }).unwrap();
        }
        assert!(b.heap_bytes() <= bound, "{} > {bound}", b.heap_bytes());
        // One alias kept once, however many handlers use it.
        let mut c = book();
        for _ in 0..10 {
            c.add_equipment(0, "state", &slots).unwrap();
        }
        assert_eq!(c.aliases.len(), 5);
    }

    #[test]
    fn a_timer_id_never_passes_a_whole_number_a_script_can_hold() {
        let mut b = book();
        b.next_timer = i32::MAX as u32;
        assert!(b.add_timer(NewTimer::After { due: 1 }).is_err());
    }

    #[test]
    fn a_state_text_that_stops_short_is_read_without_panic() {
        let mut b = book();
        b.state = "{\"a\"".to_string();
        assert_eq!(b.state_get("\"a\""), Some(""));
        b.state = "{\"a\":".to_string();
        assert_eq!(b.state_get("\"a\""), Some(""));
    }
}
