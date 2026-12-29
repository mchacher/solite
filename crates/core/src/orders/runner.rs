//! Sends the orders of the queue through the radio, several at once, between the radio's polls: a
//! device that does not answer holds back the orders to itself only. The orders to one device go
//! one after the other, in their order. The devices of an order are sent in parallel (at most
//! `MAX_COMMANDS` commands in flight in all, `CORE_COMMANDS` of them for the core's orders), the
//! answers are collected as they come, and the order is answered when every device has answered or
//! failed, unless the request is ordered (spec 094, a ventilation's `speed`): its commands are then
//! sent one after the other, the next only when the previous was acknowledged, and the first
//! failure ends the order. The radio keeps receiving other frames meanwhile.

use serde_json::Value;

use super::note::Why;
use super::queue::{Seat, waits_for};
use super::{DEADLINE_MS, MAX_ORDERS, OrderQueue, OrderReply, OrderRequest, OrderResult, Queued};
use crate::radio::{
    CommandFailure, CommandHandle, CommandTarget, MAX_COMMANDS, Radio, RadioTransport,
};

/// Commands in flight at once for the orders of the core: the rest of `MAX_COMMANDS`, one for each
/// order of the API, so that silent devices never make a person wait.
const CORE_COMMANDS: usize = MAX_COMMANDS - MAX_ORDERS;

/// An order being sent.
struct Active {
    /// What the outcome event says of the order, and its commands, in the order they are sent.
    request: OrderRequest,
    reply: Option<OrderReply>,
    /// On the queue's monotonic clock, in milliseconds.
    deadline: u64,
    seat: Seat,
    /// The steps do not account for the commands: nothing is sent, the order fails.
    invalid: bool,
    /// The place of the next command to send; past the last one when nothing more is to be sent.
    next: usize,
    /// At most `MAX_COMMANDS`.
    in_flight: Vec<(CommandHandle, usize)>,
    /// One outcome per command, in their order.
    outcomes: Vec<Option<Result<(), CommandFailure>>>,
    /// Ordered: how many steps, from the first, are complete and were reported.
    steps_reported: usize,
}

impl Active {
    fn new(queued: Queued) -> Self {
        let request = queued.request;
        // The steps must account for the commands exactly; else nothing is sent and the order fails
        // (a builder's mistake, never a panic in the radio loop).
        let invalid = request.ordered.as_ref().is_some_and(|steps| {
            let steps = steps.as_slice().iter();
            let counted: usize = steps.map(|s| usize::from(s.commands)).sum();
            counted != request.commands.len()
        });
        if invalid {
            log::error!("ordered request whose steps do not match its commands");
        }
        Active {
            reply: queued.reply,
            deadline: queued.deadline,
            seat: queued.seat,
            invalid,
            next: if invalid { request.commands.len() } else { 0 },
            in_flight: Vec::new(),
            outcomes: vec![None; request.commands.len()],
            steps_reported: 0,
            request,
        }
    }

    fn finished(&self) -> bool {
        self.next >= self.request.commands.len() && self.in_flight.is_empty()
    }

    fn waiter_gone(&self) -> bool {
        self.reply.as_ref().is_some_and(OrderReply::waiter_gone)
    }

    /// Done when at least one device took it; else the last failure, as Sowel's `lastError`. An
    /// order without a device to reach is done (Sowel skips a missing device).
    fn result(&self) -> Result<(), CommandFailure> {
        if self.request.ordered.is_some() {
            return self.ordered_result();
        }
        if self.outcomes.is_empty() || self.outcomes.iter().flatten().any(Result::is_ok) {
            return Ok(());
        }
        let mut failures = self.outcomes.iter().rev().flatten();
        Err(failures
            .find_map(|o| o.clone().err())
            .unwrap_or(CommandFailure::NoAnswer))
    }

    /// An ordered request: done only when every command succeeded (none at all is done); else
    /// the reason of the first failure. A command that was never sent (the deadline, nobody
    /// waiting, a failure before it) is a failure: `device did not answer`.
    fn ordered_result(&self) -> Result<(), CommandFailure> {
        for outcome in &self.outcomes {
            match outcome {
                Some(Ok(())) => {}
                Some(Err(reason)) => return Err(reason.clone()),
                None => return Err(CommandFailure::NoAnswer),
            }
        }
        Ok(())
    }

    /// The index of the step in progress: the first with a command not answered Ok.
    fn failed_step(&self) -> Option<usize> {
        let steps = self.request.ordered.as_ref()?.as_slice();
        let mut first = 0;
        for (index, step) in steps.iter().enumerate() {
            let range = first..first + usize::from(step.commands);
            // A range the outcomes do not have is a step that cannot be complete.
            if !self.step_done(range) {
                return Some(index);
            }
            first += usize::from(step.commands);
        }
        None
    }

    fn step_done(&self, range: std::ops::Range<usize>) -> bool {
        self.outcomes
            .get(range)
            .is_some_and(|outcomes| outcomes.iter().all(|o| matches!(o, Some(Ok(())))))
    }

    /// True when a command of the step was sent and failed: a step never sent has no event.
    fn step_was_sent(&self, index: usize) -> bool {
        let Some(steps) = &self.request.ordered else {
            return false;
        };
        let steps = steps.as_slice();
        let first: usize = steps
            .iter()
            .take(index)
            .map(|s| usize::from(s.commands))
            .sum();
        let count = steps.get(index).map_or(0, |s| usize::from(s.commands));
        self.outcomes
            .get(first..first + count)
            .is_some_and(|o| o.iter().any(|o| matches!(o, Some(Err(_)))))
    }

    /// True once a command failed: an ordered request sends nothing after it.
    fn has_failed(&self) -> bool {
        self.outcomes.iter().any(|o| matches!(o, Some(Err(_))))
    }

    /// Ordered: tells the steps whose commands all succeeded, as they complete.
    fn report_steps(&mut self, queue: &OrderQueue) {
        let Some(steps) = self.request.ordered.clone() else {
            return;
        };
        let steps = steps.as_slice();
        let mut first: usize = steps
            .iter()
            .take(self.steps_reported)
            .map(|s| usize::from(s.commands))
            .sum();
        while let Some(step) = steps.get(self.steps_reported) {
            if !self.step_done(first..first + usize::from(step.commands)) {
                break;
            }
            // A step with no command (its devices are gone) is done, and silent.
            if step.commands > 0 {
                queue.report_step(
                    self.request.equipment,
                    step.alias(),
                    Value::Bool(step.value),
                    &self.request.source,
                    Some("speed"),
                    false,
                );
            }
            first += usize::from(step.commands);
            self.steps_reported += 1;
        }
    }

    /// Tells the steps that are done and sends what can be sent; `core` is how many commands of the
    /// core's orders are in flight.
    fn advance<T: RadioTransport, C: FnMut() -> u64>(
        &mut self,
        radio: &mut Radio<T, C>,
        queue: &OrderQueue,
        now: u64,
        mut core: usize,
    ) {
        self.report_steps(queue);
        let ordered = self.request.ordered.is_some();
        // The time of the whole order: somebody waits for its end, or its steps share it. The
        // others give each command its own time, so that none is lost to a silent one before it.
        let shared = ordered || self.seat.is_http();
        // Nobody waits any more, or the time is up: what was not sent is not sent. An ordered
        // request that failed sends nothing more either.
        if self.waiter_gone() || (shared && now >= self.deadline) || (ordered && self.has_failed())
        {
            self.next = self.request.commands.len();
        }
        // Ordered: one command at a time, the next only when the previous was answered.
        let limit = if ordered { 1 } else { MAX_COMMANDS };
        while self.in_flight.len() < limit
            && radio.commands_in_flight() < MAX_COMMANDS
            && (self.seat.is_http() || core < CORE_COMMANDS)
            && let Some(command) = self.request.commands.get(self.next)
        {
            let place = self.next;
            self.next += 1;
            let target = CommandTarget {
                eui64: command.eui64,
                nwk: command.nwk,
                endpoint: command.endpoint,
            };
            let remaining = if shared {
                self.deadline.saturating_sub(now)
            } else {
                DEADLINE_MS
            };
            match radio.send_command(target, command.command, remaining) {
                Ok(handle) => {
                    self.in_flight.push((handle, place));
                    core += 1;
                }
                Err(error) => {
                    if let Some(slot) = self.outcomes.get_mut(place) {
                        *slot = Some(Err(CommandFailure::Radio(error.to_string())));
                    }
                    if ordered {
                        self.next = self.request.commands.len();
                    }
                }
            }
        }
    }

    /// The order is over: told to the clients, answered, its place given back, and its
    /// failure left to the queue for the recipe's log.
    fn end(mut self) {
        let queue = self.seat.queue().clone();
        let result = self.result();
        let failed = result.as_ref().err().map(Why::from);
        let told: OrderResult = if self.invalid {
            Err("Invalid ordered request".to_string())
        } else {
            result.map_err(|failure| failure.to_string())
        };
        if self.request.ordered.is_some() {
            finish_ordered(&queue, &self, &told);
        } else {
            queue.report(
                self.request.equipment,
                &self.request.alias,
                &self.request.value,
                &self.request.source,
                &told,
            );
            // The home marks a gate that was pressed: only a success, on the alias `command`.
            if told.is_ok() && self.request.alias == "command" {
                queue.note_command_done(self.request.equipment);
            }
        }
        if let Some(reply) = self.reply.take() {
            reply.send(told);
        }
        OrderQueue::finished(self.seat, self.request, failed);
    }

    /// The radio loop ends with this order on the way: what was sent has no answer.
    fn abandon(mut self) {
        for (_, place) in std::mem::take(&mut self.in_flight) {
            if let Some(slot) = self.outcomes.get_mut(place) {
                *slot = Some(Err(CommandFailure::Radio(
                    "stopped before the device answered".to_string(),
                )));
            }
        }
        self.end();
    }
}

/// Takes orders from the queue and sends them; the host's radio loop calls `step` after each
/// poll. Dropped with orders on the way (the radio failed, the loop stops), it ends them: their
/// waiters are answered, the clients told, their places given back.
#[derive(Default)]
pub struct OrderRunner {
    /// At most `MAX_COMMANDS`; their requests are counted in the queue's bounds.
    active: Vec<Active>,
}

impl Drop for OrderRunner {
    fn drop(&mut self) {
        for active in self.active.drain(..) {
            active.abandon();
        }
    }
}

impl OrderRunner {
    pub fn new() -> Self {
        OrderRunner::default()
    }

    /// True while an order is being sent.
    pub fn busy(&self) -> bool {
        !self.active.is_empty()
    }

    /// Commands in flight of the core's orders.
    fn core_commands(&self) -> usize {
        self.active
            .iter()
            .filter(|a| !a.seat.is_http())
            .map(|a| a.in_flight.len())
            .sum()
    }

    /// Collects the answers, sends what can be sent, answers the finished orders and takes the next
    /// ones. `now` is the queue's clock (monotonic milliseconds).
    pub fn step<T: RadioTransport, C: FnMut() -> u64>(
        &mut self,
        radio: &mut Radio<T, C>,
        queue: &OrderQueue,
        now: u64,
    ) {
        for (handle, result) in radio.take_command_results() {
            for active in &mut self.active {
                let Some(at) = active.in_flight.iter().position(|(h, _)| *h == handle) else {
                    continue;
                };
                let (_, place) = active.in_flight.remove(at);
                if let Some(slot) = active.outcomes.get_mut(place) {
                    *slot = Some(result);
                }
                break;
            }
        }
        let mut index = 0;
        while index < self.active.len() {
            let core = self.core_commands();
            self.active[index].advance(radio, queue, now, core);
            if self.active[index].finished() {
                self.active.remove(index).end();
            } else {
                index += 1;
            }
        }
        // An order with nothing to send ends at once: the queue's bound ends this loop.
        while self.active.len() < MAX_COMMANDS && radio.commands_in_flight() < MAX_COMMANDS {
            let core = self.core_commands();
            let held = |request: &OrderRequest| {
                let mut active = self.active.iter();
                active.any(|a| waits_for(request, &a.request))
            };
            let Some(queued) = queue.take_free(now, core < CORE_COMMANDS, &held) else {
                break;
            };
            let mut active = Active::new(queued);
            active.advance(radio, queue, now, core);
            if active.finished() {
                active.end();
            } else {
                self.active.push(active);
            }
        }
    }
}

/// The events at the end of an ordered request (Sowel's `executeVmcSpeed`): on success the
/// summary of the logical order, then its new value; on a failure the failed step's own
/// `equipment.order.failed` (never one on the logical order), then each step already done summed
/// up as a composite `equipment.order.executed`.
fn finish_ordered(queue: &OrderQueue, active: &Active, result: &OrderResult) {
    match result {
        Ok(()) => {
            queue.report_step(
                active.request.equipment,
                &active.request.alias,
                active.request.value.clone(),
                &active.request.source,
                None,
                true,
            );
            queue.speed_reached(active.request.equipment, active.request.value.clone());
        }
        Err(reason) => {
            let Some(steps) = &active.request.ordered else {
                return;
            };
            let steps = steps.as_slice();
            let Some(failed) = active.failed_step() else {
                return;
            };
            // Only a step with a command that was sent and failed is told; a step never sent
            // (the deadline, a gone waiter) has no event.
            if let Some(step) = steps.get(failed).filter(|_| active.step_was_sent(failed)) {
                queue.report(
                    active.request.equipment,
                    step.alias(),
                    &Value::Bool(step.value),
                    &active.request.source,
                    &Err(reason.clone()),
                );
            }
            for step in steps.iter().take(failed).filter(|s| s.commands > 0) {
                queue.report_step(
                    active.request.equipment,
                    step.alias(),
                    Value::Bool(step.value),
                    &active.request.source,
                    None,
                    true,
                );
            }
        }
    }
}
