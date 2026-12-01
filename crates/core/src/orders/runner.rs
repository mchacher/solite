//! Sends the orders of the queue through the radio, one at a time, between the radio's polls: the
//! devices of an order are sent in parallel (at most `MAX_COMMANDS` in flight), the answers are
//! collected as they come, and the order is answered when every device has answered or failed,
//! unless the request is ordered (spec 094, a ventilation's `speed`): its commands are then sent
//! one after the other, the next only when the previous was acknowledged, and the first failure
//! ends the order. The radio keeps receiving other frames meanwhile.

use std::collections::VecDeque;

use serde_json::Value;

use super::{
    DeviceCommand, OrderQueue, OrderReply, OrderRequest, OrderResult, OrderSource, OrderedSteps,
};
use crate::devices::Id;
use crate::radio::{CommandHandle, CommandTarget, MAX_COMMANDS, Radio, RadioTransport};

/// The order being sent.
struct Active {
    /// What the outcome event says of the order.
    equipment: Id,
    alias: String,
    value: Value,
    source: Option<OrderSource>,
    reply: Option<OrderReply>,
    /// On the queue's monotonic clock, in milliseconds.
    deadline: u64,
    /// Commands not sent yet, with their place in the order; at most the order's devices.
    pending: VecDeque<(usize, DeviceCommand)>,
    /// At most `MAX_COMMANDS`.
    in_flight: Vec<(CommandHandle, usize)>,
    /// One outcome per device, in the order of the order's commands.
    outcomes: Vec<Option<Result<(), String>>>,
    /// The steps of an ordered request; `None` for the others.
    steps: Option<OrderedSteps>,
    /// Ordered: how many steps, from the first, are complete and were reported.
    steps_reported: usize,
}

impl Active {
    fn finished(&self) -> bool {
        self.pending.is_empty() && self.in_flight.is_empty()
    }

    /// Done when at least one device took it; else the last failure's reason, as Sowel's
    /// `lastError`. An order without a device to reach is done (Sowel skips a missing device).
    fn result(&self) -> OrderResult {
        if self.steps.is_some() {
            return self.ordered_result();
        }
        if self.outcomes.is_empty() || self.outcomes.iter().flatten().any(Result::is_ok) {
            return Ok(());
        }
        let last = self
            .outcomes
            .iter()
            .rev()
            .flatten()
            .find_map(|o| o.clone().err());
        Err(last.unwrap_or_else(|| "device did not answer".to_string()))
    }
}

impl Active {
    /// An ordered request: done only when every command succeeded (none at all is done); else
    /// the reason of the first failure. A command that was never sent (the deadline, nobody
    /// waiting, a failure before it) is a failure: `device did not answer`.
    fn ordered_result(&self) -> OrderResult {
        for outcome in &self.outcomes {
            match outcome {
                Some(Ok(())) => {}
                Some(Err(reason)) => return Err(reason.clone()),
                None => return Err("device did not answer".to_string()),
            }
        }
        Ok(())
    }

    /// The index of the step in progress: the first with a command not answered Ok.
    fn failed_step(&self) -> Option<usize> {
        let steps = self.steps.as_ref()?.as_slice();
        let mut first = 0;
        for (index, step) in steps.iter().enumerate() {
            let range = first..first + usize::from(step.commands);
            // A range the outcomes do not have is a step that cannot be complete.
            if !self
                .outcomes
                .get(range)
                .is_some_and(|outcomes| outcomes.iter().all(|o| matches!(o, Some(Ok(())))))
            {
                return Some(index);
            }
            first += usize::from(step.commands);
        }
        None
    }

    /// True when a command of the step was sent and failed: a step never sent has no event.
    fn step_was_sent(&self, index: usize) -> bool {
        let Some(steps) = &self.steps else {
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
}

/// Takes orders from the queue and sends them; the host's radio loop calls `step` after each
/// poll.
#[derive(Default)]
pub struct OrderRunner {
    active: Option<Active>,
}

impl OrderRunner {
    pub fn new() -> Self {
        OrderRunner::default()
    }

    /// True while an order is being sent.
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }

    /// Collects the answers, sends what can be sent, answers a finished order and takes the next
    /// one. `now` is the queue's clock (monotonic milliseconds).
    pub fn step<T: RadioTransport, C: FnMut() -> u64>(
        &mut self,
        radio: &mut Radio<T, C>,
        queue: &OrderQueue,
        now: u64,
    ) {
        if self.active.is_none()
            && let Some(queued) = queue.take(now)
        {
            let OrderRequest {
                equipment,
                alias,
                value,
                source,
                commands,
                ordered,
            } = queued.request;
            let mut outcomes = vec![None; commands.len()];
            let mut pending: VecDeque<(usize, DeviceCommand)> =
                commands.into_iter().enumerate().collect();
            // The steps must account for the commands exactly; else nothing is sent and the
            // order fails (a builder's mistake, never a panic in the radio loop).
            if let Some(steps) = &ordered {
                let counted: usize = steps
                    .as_slice()
                    .iter()
                    .map(|s| usize::from(s.commands))
                    .sum();
                if counted != pending.len() {
                    log::error!("ordered request whose steps do not match its commands");
                    pending.clear();
                    outcomes = vec![Some(Err("Invalid ordered request".to_string()))];
                }
            }
            self.active = Some(Active {
                equipment,
                alias,
                value,
                source,
                reply: queued.reply,
                deadline: queued.deadline,
                outcomes,
                pending,
                in_flight: Vec::new(),
                steps: ordered,
                steps_reported: 0,
            });
        }
        if let Some(active) = &mut self.active {
            for (handle, result) in radio.take_command_results() {
                let Some(at) = active.in_flight.iter().position(|(h, _)| *h == handle) else {
                    continue;
                };
                let (_, place) = active.in_flight.remove(at);
                if let Some(slot) = active.outcomes.get_mut(place) {
                    *slot = Some(result.map_err(|failure| failure.to_string()));
                }
            }
            // Ordered: the steps whose commands all succeeded are told, as they complete.
            if let Some(steps) = &active.steps {
                let steps = steps.as_slice();
                let mut first: usize = steps
                    .iter()
                    .take(active.steps_reported)
                    .map(|s| usize::from(s.commands))
                    .sum();
                while let Some(step) = steps.get(active.steps_reported) {
                    let range = first..first + usize::from(step.commands);
                    if !active
                        .outcomes
                        .get(range)
                        .is_some_and(|outcomes| outcomes.iter().all(|o| matches!(o, Some(Ok(())))))
                    {
                        break;
                    }
                    // A step with no command (its devices are gone) is done, and silent.
                    if step.commands > 0 {
                        queue.report_step(
                            active.equipment,
                            step.alias(),
                            Value::Bool(step.value),
                            &active.source,
                            Some("speed"),
                            false,
                        );
                    }
                    first += usize::from(step.commands);
                    active.steps_reported += 1;
                }
            }
            // Nobody waits any more, or the time is up: what was not sent is not sent. An ordered
            // request that failed sends nothing more either.
            let waiter_gone = active.reply.as_ref().is_some_and(OrderReply::waiter_gone);
            if waiter_gone
                || now >= active.deadline
                || (active.steps.is_some() && active.has_failed())
            {
                active.pending.clear();
            }
            // Ordered: one command at a time, the next only when the previous was answered.
            let limit = if active.steps.is_some() {
                1
            } else {
                MAX_COMMANDS
            };
            while active.in_flight.len() < limit
                && let Some((place, command)) = active.pending.pop_front()
            {
                let target = CommandTarget {
                    eui64: command.eui64,
                    nwk: command.nwk,
                    endpoint: command.endpoint,
                };
                let remaining = active.deadline.saturating_sub(now);
                match radio.send_command(target, command.command, remaining) {
                    Ok(handle) => active.in_flight.push((handle, place)),
                    Err(error) => {
                        if let Some(slot) = active.outcomes.get_mut(place) {
                            *slot = Some(Err(error.to_string()));
                        }
                        if active.steps.is_some() {
                            active.pending.clear();
                        }
                    }
                }
            }
            if active.finished() {
                let result = active.result();
                if active.steps.is_some() {
                    finish_ordered(queue, active, &result);
                } else {
                    queue.report(
                        active.equipment,
                        &active.alias,
                        &active.value,
                        &active.source,
                        &result,
                    );
                    // The home marks a gate that was pressed: only a success, on the alias
                    // `command`.
                    if result.is_ok() && active.alias == "command" {
                        queue.note_command_done(active.equipment);
                    }
                }
                if let Some(reply) = active.reply.take() {
                    reply.send(result);
                }
                self.active = None;
                queue.done();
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
                active.equipment,
                &active.alias,
                active.value.clone(),
                &active.source,
                None,
                true,
            );
            queue.speed_reached(active.equipment, active.value.clone());
        }
        Err(reason) => {
            let Some(steps) = &active.steps else {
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
                    active.equipment,
                    step.alias(),
                    &Value::Bool(step.value),
                    &active.source,
                    &Err(reason.clone()),
                );
            }
            for step in steps.iter().take(failed).filter(|s| s.commands > 0) {
                queue.report_step(
                    active.equipment,
                    step.alias(),
                    Value::Bool(step.value),
                    &active.source,
                    None,
                    true,
                );
            }
        }
    }
}
