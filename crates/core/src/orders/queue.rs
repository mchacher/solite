//! The queue of orders between whoever asks and the radio loop, with the slot an answer comes
//! back through. Bounded: at most `MAX_ORDERS` orders of the API in the system (waiting or being
//! sent), so the HTTP workers waiting for them never take them all; the orders the core gives
//! itself (a recipe's, nobody waits for them) have their own bound, `MAX_UNATTENDED`. The runner
//! takes a waiting order of the API before a waiting order of the core, and the orders to one device
//! in their order. A newer order removes the older ones of the core it replaces.
//!
//! An order that failed is never sent again: when its device is back, the box cannot tell a power
//! cut that ended from somebody who has just used the switch.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use serde_json::Value;

use super::note::{OrderNote, Why};
use super::{DeviceCommand, OrderRequest, OrderSource};
use crate::devices::Id;
use crate::live::{EngineEvent, LiveHandle, Topic};
use crate::radio::zcl::{self, Command};

/// Orders of the API in the system at once (waiting in the queue, plus the one being sent if it
/// is one of them); one more is refused. With 4 HTTP workers, at least 2 stay free for reads.
pub const MAX_ORDERS: usize = 2;
/// Orders the core gave itself (a recipe's) in the system, waiting or being sent; one more is
/// dropped. An order of a recipe that failed keeps its place until its line is in the recipe's log or
/// a new order needs it. A recipe
/// switches at most 16 lights at a time, so this holds two switchings at once of lights of one
/// module; each further module of a light takes a place more (spec 122).
pub const MAX_UNATTENDED: usize = 32;
/// An order is answered, and never sent, after this long in milliseconds: in the system for an
/// order of the API; from the moment the runner takes it for one of the core, nobody waiting.
pub const DEADLINE_MS: u64 = 12_000;
/// An order of the core waits at most this long for the runner to take it, in milliseconds: longer
/// than the queue full of silent devices takes (six at a time, `DEADLINE_MS` each: 72 s), and than
/// the radio's start.
pub const MAX_WAIT_MS: u64 = 120_000;
/// Lines given to the recipes' logs at once (`take_notes`).
const MAX_NOTES: usize = 4;
/// What an order that was not sent in time is answered with.
const NOT_SENT: &str = "device did not answer";

/// Builds and sends the outcome event of an order, if a client listens to `equipments`.
fn report(
    live: &Option<LiveHandle>,
    equipment: Id,
    alias: &str,
    value: &Value,
    source: &Option<OrderSource>,
    result: &OrderResult,
) {
    let Some(live) = live else {
        return;
    };
    live.emit(Topic::Equipments, || match result {
        Ok(()) => EngineEvent::EquipmentOrderExecuted {
            equipment_id: equipment,
            order_alias: alias.to_string(),
            value: value.clone(),
            source: source.clone(),
            part_of: None,
            composite: false,
        },
        Err(error) => EngineEvent::EquipmentOrderFailed {
            equipment_id: equipment,
            order_alias: alias.to_string(),
            value: value.clone(),
            error: error.clone(),
            source: source.clone(),
        },
    });
}

/// The queue is full: `MAX_ORDERS` orders of the API (or `MAX_UNATTENDED` of the core) are in the
/// system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Busy;

/// The outcome of an order: done when at least one device took it, else the reason of the last
/// failure; for an ordered request (spec 094), done only when every command succeeded, else the
/// reason of the first failure.
pub type OrderResult = Result<(), String>;

/// The slot an answer goes through.
#[derive(Debug, Default)]
struct Slot {
    result: Mutex<Option<OrderResult>>,
    ready: Condvar,
}

/// The side that waits for the answer (an HTTP worker).
#[derive(Debug)]
pub struct OrderWait(Arc<Slot>);

/// The side that gives the answer (the radio loop). Dropped without an answer, it answers that the
/// device did not.
#[derive(Debug)]
pub struct OrderReply(Arc<Slot>);

fn slot() -> (OrderWait, OrderReply) {
    let slot = Arc::new(Slot::default());
    (OrderWait(Arc::clone(&slot)), OrderReply(slot))
}

impl OrderWait {
    /// Waits for the answer at most `timeout`; an answer that does not come is the device not
    /// answering.
    pub fn wait(self, timeout: Duration) -> OrderResult {
        let guard = self.0.result.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut guard, _) = self
            .0
            .ready
            .wait_timeout_while(guard, timeout, |result| result.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        guard.take().unwrap_or_else(|| Err(NOT_SENT.to_string()))
    }
}

impl OrderReply {
    /// Gives the answer; the waiter wakes up.
    pub fn send(self, result: OrderResult) {
        self.set(result);
    }

    fn set(&self, result: OrderResult) {
        let mut guard = self.0.result.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.is_none() {
            *guard = Some(result);
            self.0.ready.notify_all();
        }
    }

    /// True when nobody waits for the answer any more.
    pub fn waiter_gone(&self) -> bool {
        Arc::strong_count(&self.0) == 1
    }
}

impl Drop for OrderReply {
    fn drop(&mut self) {
        self.set(Err(NOT_SENT.to_string()));
    }
}

/// An order taken from the queue.
#[derive(Debug)]
pub struct Queued {
    pub request: OrderRequest,
    /// `None` for an order the core itself gave: nobody waits for it.
    pub reply: Option<OrderReply>,
    /// The time (on the queue's clock) after which it is neither sent nor waited for: for an order
    /// of the core, `DEADLINE_MS` from now.
    pub deadline: u64,
    /// Its place in the system, given back when this is dropped.
    pub seat: Seat,
}

/// The place of an order that was taken: given back when dropped, whatever way its sending ends.
#[derive(Debug)]
pub struct Seat {
    queue: OrderQueue,
    http: bool,
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut inner = self.queue.inner();
        let taken = if self.http {
            &mut inner.taken_http
        } else {
            &mut inner.taken_core
        };
        *taken = taken.saturating_sub(1);
    }
}

impl Seat {
    /// True for an order of the API.
    pub(super) fn is_http(&self) -> bool {
        self.http
    }

    pub(super) fn queue(&self) -> &OrderQueue {
        &self.queue
    }
}

/// An order in the queue.
#[derive(Debug)]
struct Entry {
    request: OrderRequest,
    /// As in `Queued`; the deadline of an order of the API runs from its arrival.
    reply: Option<OrderReply>,
    /// The time after which it is not sent.
    until: u64,
    /// Set for an order of a recipe that is over and failed, until the recipe's log says it.
    failed: Option<Why>,
}

impl Entry {
    fn waits(&self) -> bool {
        self.failed.is_none()
    }

    /// Takes away from this waiting order of the core what a newer order replaces; false when
    /// nothing is left of it. The outputs the newer one drives under the same alias of the same
    /// equipment, but for a toggle, which replaces nothing and is not replaced (two of them are not
    /// one). For an order of the API, sent before this one though it came after it (`first`), also
    /// whatever would undo it, under any alias or equipment.
    fn give_way(&mut self, newer: &OrderRequest, first: bool) -> bool {
        if !self.waits() {
            return true;
        }
        let same = self.request.equipment == newer.equipment && self.request.alias == newer.alias;
        let replaced = |older: &DeviceCommand| {
            newer.commands.iter().any(|c| {
                let toggles = [older, c].map(|c| c.command == Command::Toggle);
                (same && same_output(older, c) && toggles == [false, false])
                    || (first && toggles != [true, true] && would_undo(older, c))
            })
        };
        let nothing_to_send = self.request.commands.is_empty();
        if self.request.ordered.is_some() {
            // Steps make sense together only.
            if same || self.request.commands.iter().any(replaced) {
                return false;
            }
        } else {
            self.request.commands.retain(|c| !replaced(c));
        }
        !self.request.commands.is_empty() || (nothing_to_send && !same)
    }
}

/// Whether the output is on after a command of the On/Off or Level Control cluster: `None` for a
/// toggle, which does not say, and for another cluster.
fn on_after(command: Command) -> Option<bool> {
    match command {
        Command::On => Some(true),
        Command::Off => Some(false),
        Command::MoveToLevel(level) => Some(level > 0),
        _ => None,
    }
}

/// True when both commands go to one output of one device.
fn same_output(one: &DeviceCommand, other: &DeviceCommand) -> bool {
    one.eui64 == other.eui64 && one.endpoint == other.endpoint
}

/// True when sending `older` after `newer` would undo it: the same output, and either the same
/// cluster (state, colour, shutter, setpoint) or a level and a state that disagree on on and off.
fn would_undo(older: &DeviceCommand, newer: &DeviceCommand) -> bool {
    let clusters = (older.command.cluster(), newer.command.cluster());
    let power = |cluster| matches!(cluster, zcl::CLUSTER_ON_OFF | zcl::CLUSTER_LEVEL_CONTROL);
    same_output(older, newer)
        && (clusters.0 == clusters.1
            || (power(clusters.0)
                && power(clusters.1)
                && on_after(older.command) != on_after(newer.command)))
}

/// The two relays of a ventilation: a mode or a recipe that orders both by their own alias has them
/// commanded one after the other, as they were given.
const VENTILATION_RELAYS: [&str; 2] = ["low", "high"];

/// True when both orders name a relay of one ventilation.
fn one_ventilation(one: &OrderRequest, other: &OrderRequest) -> bool {
    let relay = |r: &OrderRequest| VENTILATION_RELAYS.contains(&r.alias.as_str());
    one.equipment == other.equipment && relay(one) && relay(other)
}

/// True when `later` is not to be sent before `earlier` ended: they share a device, or they drive
/// the two relays of one ventilation.
pub(super) fn waits_for(later: &OrderRequest, earlier: &OrderRequest) -> bool {
    let shared = later
        .commands
        .iter()
        .any(|c| earlier.commands.iter().any(|e| e.eui64 == c.eui64));
    shared || one_ventilation(later, earlier)
}

/// A monotonic clock in milliseconds, given by the host.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

struct Inner {
    /// The clock the deadlines of the orders of the API are read on, when the host gave one.
    clock: Option<Clock>,
    /// Orders of the API: at most `MAX_ORDERS` with the ones taken.
    waiting: VecDeque<Entry>,
    /// Orders of the core, waiting, and the ones that failed and are to be told to a recipe's log: at
    /// most `MAX_UNATTENDED` with the ones taken. An order that ended leaves its place to a new one.
    unattended: VecDeque<Entry>,
    /// Orders of the API, and of the core, taken and not done.
    taken_http: usize,
    taken_core: usize,
    /// Where `equipment.order.executed|failed` go (spec 013), when the host listens.
    live: Option<LiveHandle>,
    /// The equipments whose order on the alias `command` succeeded, for the home to read at its
    /// next turn (spec 091: a gate's press mark). At most `MAX_ORDERS`; past it the oldest is
    /// dropped, which only loses an `unknown` display.
    finished_commands: VecDeque<Id>,
}

impl Default for Inner {
    fn default() -> Self {
        Inner {
            clock: None,
            // Its bound, so that it never grows past it.
            waiting: VecDeque::with_capacity(MAX_ORDERS),
            unattended: VecDeque::new(),
            taken_http: 0,
            taken_core: 0,
            live: None,
            finished_commands: VecDeque::new(),
        }
    }
}

impl Inner {
    /// Makes room for one order of the core, at the cost of the oldest one that ended; false when
    /// every place is taken by an order to send.
    fn make_room(&mut self) -> bool {
        if self.unattended.len() + self.taken_core < MAX_UNATTENDED {
            return true;
        }
        let ended = self.unattended.iter().position(|e| !e.waits());
        ended.is_some_and(|at| self.unattended.remove(at).is_some())
    }

    /// Keeps the failed order of a recipe until the home writes its line in the recipe's log.
    fn note_failure(&mut self, mut request: OrderRequest, why: Why) {
        if matches!(request.source, Some(OrderSource::Recipe { .. })) && self.make_room() {
            request.commands = Vec::new();
            self.unattended.push_back(Entry {
                request,
                reply: None,
                until: u64::MAX,
                failed: Some(why),
            });
        }
    }

    /// Ends what waited too long, or whose waiter is gone, without sending it (its waiter, if any,
    /// is told the device did not answer).
    fn expire(&mut self, now: u64) {
        for http in [true, false] {
            let mut at = 0;
            loop {
                let list = if http {
                    &mut self.waiting
                } else {
                    &mut self.unattended
                };
                let Some(entry) = list.get_mut(at) else {
                    break;
                };
                let gone = entry.reply.as_ref().is_some_and(OrderReply::waiter_gone);
                if now < entry.until && !gone {
                    at += 1;
                    continue;
                }
                let Some(entry) = list.remove(at) else {
                    break;
                };
                let request = entry.request;
                report(
                    &self.live,
                    request.equipment,
                    &request.alias,
                    &request.value,
                    &request.source,
                    &Err(NOT_SENT.to_string()),
                );
                // It goes to the back of the list, over: the loop passes it.
                self.note_failure(request, Why::NoAnswer);
            }
        }
    }
}

/// The queue: a handle that is cloned to wherever orders are given or taken.
#[derive(Clone, Default)]
pub struct OrderQueue(Arc<Mutex<Inner>>);

impl std::fmt::Debug for OrderQueue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OrderQueue")
            .field("len", &self.len())
            .finish()
    }
}

impl OrderQueue {
    pub fn new() -> Self {
        OrderQueue::default()
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Gives the queue the hub the outcomes of orders are told to.
    pub fn set_live(&self, live: LiveHandle) {
        self.inner().live = Some(live);
    }

    /// Tells the clients how an order ended: `equipment.order.executed`, or `failed` with the
    /// reason (Sowel's events of the same names, with the order's source when it has one).
    pub fn report(
        &self,
        equipment: Id,
        alias: &str,
        value: &Value,
        source: &Option<OrderSource>,
        result: &OrderResult,
    ) {
        let live = self.inner().live.clone();
        report(&live, equipment, alias, value, source, result);
    }

    /// Tells the clients a step of an ordered request succeeded (`equipment.order.executed`
    /// with Sowel's `partOf`, the logical order it belongs to), or, with `composite`, a summary:
    /// the logical order itself, or a step that was done before another failed (spec 094).
    pub fn report_step(
        &self,
        equipment: Id,
        alias: &str,
        value: Value,
        source: &Option<OrderSource>,
        part_of: Option<&'static str>,
        composite: bool,
    ) {
        let live = self.inner().live.clone();
        let Some(live) = live else {
            return;
        };
        live.emit(Topic::Equipments, || EngineEvent::EquipmentOrderExecuted {
            equipment_id: equipment,
            order_alias: alias.to_string(),
            value,
            source: source.clone(),
            part_of,
            composite,
        });
    }

    /// Tells the clients a ventilation reached a speed: `equipment.data.changed` on the alias
    /// `speed`, with no previous value (Sowel's optimistic reflection of `executeVmcSpeed`).
    pub fn speed_reached(&self, equipment: Id, speed: Value) {
        let live = self.inner().live.clone();
        let Some(live) = live else {
            return;
        };
        live.emit(Topic::Equipments, || EngineEvent::EquipmentDataChanged {
            equipment_id: equipment,
            alias: "speed".to_string(),
            value: speed,
            previous: None,
        });
    }

    /// Notes that an order on the alias `command` of `equipment` succeeded (the runner, after
    /// `report`). Bounded by `MAX_ORDERS`: the oldest goes when it is full.
    pub fn note_command_done(&self, equipment: Id) {
        let mut inner = self.inner();
        if inner.finished_commands.len() >= MAX_ORDERS {
            inner.finished_commands.pop_front();
        }
        inner.finished_commands.push_back(equipment);
    }

    /// The equipments whose `command` order succeeded since the last call, oldest first; the list
    /// is emptied (the home, at its next turn).
    pub fn take_finished_commands(&self) -> Vec<Id> {
        self.inner().finished_commands.drain(..).collect()
    }

    /// Gives the queue the monotonic clock (milliseconds) its deadlines are counted on: the
    /// wall clock can jump, and the HTTP waiter does not. The runner is given the same clock's
    /// time.
    pub fn set_clock(&self, clock: Clock) {
        self.inner().clock = Some(clock);
    }

    /// The time on the queue's clock; `None` until `set_clock`.
    pub fn now(&self) -> Option<u64> {
        let clock = self.inner().clock.clone();
        clock.map(|c| c())
    }

    /// Puts an order in the queue at `now` (on the queue's clock). An order with a reply slot is
    /// the API's, its deadline `DEADLINE_MS` later: `Err(Busy)` when `MAX_ORDERS` of them are
    /// already in the system. An order without one is the core's, sent within `MAX_WAIT_MS`:
    /// `Err(Busy)` when `MAX_UNATTENDED` of them are in the system. The orders of the core this one
    /// replaces leave the queue.
    pub fn push(
        &self,
        request: OrderRequest,
        reply: Option<OrderReply>,
        now: u64,
    ) -> Result<(), Busy> {
        let mut inner = self.inner();
        let http = reply.is_some();
        if http && inner.waiting.len() + inner.taken_http >= MAX_ORDERS {
            return Err(Busy);
        }
        inner.unattended.retain_mut(|e| e.give_way(&request, http));
        if !http && !inner.make_room() {
            return Err(Busy);
        }
        let (list, wait) = if http {
            (&mut inner.waiting, DEADLINE_MS)
        } else {
            (&mut inner.unattended, MAX_WAIT_MS)
        };
        list.push_back(Entry {
            request,
            reply,
            until: now.saturating_add(wait),
            failed: None,
        });
        Ok(())
    }

    /// An order for the core's own use (a recipe): nobody waits for the answer.
    pub fn push_unattended(&self, request: OrderRequest, now: u64) -> Result<(), Busy> {
        self.push(request, None, now)
    }

    /// An order for a caller that waits for the answer: the queue and the wait.
    pub fn push_waited(&self, request: OrderRequest, now: u64) -> Result<OrderWait, Busy> {
        let (wait, reply) = slot();
        self.push(request, Some(reply), now)?;
        Ok(wait)
    }

    /// The next order to send at `now`, whatever is on the way (`take_free`).
    pub fn take(&self, now: u64) -> Option<Queued> {
        self.take_free(now, true, &|_| false)
    }

    /// The next order to send at `now`: the first waiting order of the API, else (with `core`) the
    /// first of the core. An order that `held` says yes to, or that must wait for one before it
    /// (`waits_for`), lets the next ones pass: the orders to one device keep their order. An order
    /// past its time, or whose waiter is gone, is dropped without being sent. The order returned
    /// has its place in the system until its `seat` is dropped.
    pub(super) fn take_free(
        &self,
        now: u64,
        core: bool,
        held: &dyn Fn(&OrderRequest) -> bool,
    ) -> Option<Queued> {
        let mut inner = self.inner();
        inner.expire(now);
        let free = |list: &VecDeque<Entry>, before: Option<&VecDeque<Entry>>| {
            list.iter().enumerate().position(|(at, entry)| {
                entry.waits()
                    && !held(&entry.request)
                    && !before
                        .into_iter()
                        .flatten()
                        .chain(list.iter().take(at))
                        .any(|e| e.waits() && waits_for(&entry.request, &e.request))
            })
        };
        let (entry, http) = if let Some(at) = free(&inner.waiting, None) {
            (inner.waiting.remove(at)?, true)
        } else if core {
            let at = free(&inner.unattended, Some(&inner.waiting))?;
            (inner.unattended.remove(at)?, false)
        } else {
            return None;
        };
        let deadline = if http {
            inner.taken_http += 1;
            entry.until
        } else {
            inner.taken_core += 1;
            now.saturating_add(DEADLINE_MS)
        };
        drop(inner);
        Some(Queued {
            request: entry.request,
            reply: entry.reply,
            deadline,
            seat: Seat {
                queue: self.clone(),
                http,
            },
        })
    }

    /// The order of this seat is over: its place is given back. `failed` is why it failed; `None`:
    /// it succeeded.
    pub(super) fn finished(seat: Seat, request: OrderRequest, failed: Option<Why>) {
        let queue = seat.queue.clone();
        drop(seat);
        if let Some(why) = failed {
            queue.inner().note_failure(request, why);
        }
    }

    /// What the recipes' logs are to say of the orders that failed, the oldest first: at most
    /// `MAX_NOTES` at a time, the home's lock being held meanwhile.
    pub(crate) fn take_notes(&self) -> Vec<OrderNote> {
        let mut inner = self.inner();
        let mut notes = Vec::new();
        inner.unattended.retain_mut(|entry| {
            let Some(why) = entry.failed.filter(|_| notes.len() < MAX_NOTES) else {
                return true;
            };
            if let Some(OrderSource::Recipe { instance_id, .. }) = &entry.request.source {
                notes.push(OrderNote {
                    instance: *instance_id,
                    equipment: entry.request.equipment,
                    alias: std::mem::take(&mut entry.request.alias),
                    value: entry.request.value.take(),
                    why,
                });
            }
            false
        });
        notes
    }

    /// Orders in the system: waiting (the API's and the core's), plus the ones being sent.
    pub fn len(&self) -> usize {
        let inner = self.inner();
        inner.waiting.len()
            + inner.unattended.iter().filter(|e| e.waits()).count()
            + inner.taken_http
            + inner.taken_core
    }

    /// Orders of the core waiting in the queue.
    pub fn unattended_len(&self) -> usize {
        let inner = self.inner();
        inner.unattended.iter().filter(|e| e.waits()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_order_undoes_a_newer_one_of_its_output_that_it_contradicts() {
        use Command::{MoveToColor, MoveToColorTemperature, MoveToLevel, Off, On};
        let to = |command, endpoint| DeviceCommand {
            eui64: [7; 8],
            nwk: None,
            endpoint,
            command,
        };
        let undoes = |older, newer| would_undo(&to(older, 1), &to(newer, 1));
        // A light turned on by its level is not turned off by an old state, nor the reverse.
        assert!(undoes(Off, MoveToLevel(120)));
        assert!(undoes(MoveToLevel(120), Off));
        assert!(undoes(Off, On) && undoes(MoveToLevel(10), MoveToLevel(200)));
        // They agree: the level still is to be sent.
        assert!(!undoes(MoveToLevel(120), On));
        assert!(!undoes(Off, MoveToLevel(0)));
        // The colour is one thing, the light another.
        assert!(undoes(
            MoveToColorTemperature(300),
            MoveToColor { x: 1, y: 1 }
        ));
        assert!(!undoes(MoveToColorTemperature(300), Off));
        // A shutter's position and its moves are one thing.
        assert!(undoes(
            Command::ShutterClose,
            Command::GoToLiftPercentage(30)
        ));
        // The other output of a relay is another light.
        assert!(!would_undo(&to(Off, 1), &to(On, 2)));
    }
}
