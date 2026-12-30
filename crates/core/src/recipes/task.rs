//! The recipes' task (spec 099, R3): the only thing that calls a recipe. It does one unit of work
//! per `step`, in three phases: **plan** under the home lock (what to call and what the call needs,
//! copied out), **call** with no lock held (the recipe reaches the home through a `LockedHost`,
//! which takes the lock for one read or one order), **apply** under the lock (what the call gave:
//! the state, the listen set, the lines logged, a failure). The radio's loop and the API never wait
//! for a call: they wait at most for one of these short holds.
//!
//! Order of the units, at each step: (a) a write of the home's own; (b) a settle waiting or in
//! progress; (c) a failed script whose restart is due, then the instances waiting to start; (d) the
//! next delivery (an event for one instance), in the order the events came; (e) the timers due.
//! An API write and a recipe job's load step (`TaskInbox`) are served by the thread that runs the
//! task before each step (`serve`), so they go between two sub-units of a settle.
//!
//! The thread that runs the task sleeps on one `TaskInbox`, a mutex with a condvar: no channel
//! between the task and its callers, whose waits are bounded where the spec says so.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;
use solite_recipe_sdk::{Clock, Deadline, ErrorKind, Host, Level, Recipe, RecipeError};

use super::locked_host::{CallContext, HomeAccess, LockedHost};
use super::native::RecipeName;
use super::runners::RecipeRunners;
#[cfg(feature = "script-recipes")]
use super::script::steps::{LoadAnswer, LoadStep};
use super::units::{CallPlan, Checked, InternalWrite, PruneCall, StartPlan, ValidatePlan};
use super::{MAX_INSTANCES, RECIPE_WRITE_WAIT_MS, SCRIPT_TURN_LIMIT_MS, Settle};
use crate::api::{Response, error, failure, json, no_content};
use crate::devices::Id;
use crate::engine::LoadMeter;
use crate::failure::{Failure, Outcome};
use crate::home::{CLOCK_SET_AFTER_MS, Home};
use crate::orders::Clock as ClockFn;

/// The longest the task sleeps without a doorbell, on the monotonic clock, in milliseconds: a
/// timer, a restart or a deadline is never read more than this late.
pub const IDLE_MAX_MS: u64 = 1000;
/// The task's units at most that a `LoopRecipes::Inline` driver runs in one turn of the radio's
/// loop: a unit that keeps answering `Worked` cannot hold the loop.
pub const INLINE_UNITS_PER_TURN: usize = 64;

/// The two clocks the task reads: the wall clock (dates written, zones' readings) and the
/// monotonic one (timers, deadlines, orders).
#[derive(Clone)]
pub struct TaskClocks {
    pub wall: ClockFn,
    pub mono: ClockFn,
}

/// What a `step` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// One unit ran: ask again.
    Worked,
    /// A burst of calls (`SCRIPT_TURN_LIMIT_MS`) ended: the thread rests one tick, so that the idle
    /// task of its core and a write waiting go first.
    Yield,
    /// Nothing to do before this time on the monotonic clock (at most `IDLE_MAX_MS` ahead).
    Idle { until: u64 },
}

/// The settle in progress: its sub-units one `step` at a time, so that a write waiting goes first.
struct SettleRun {
    change: Settle,
    phase: SettlePhase,
    ids: Vec<Id>,
    next: usize,
    pruned: Vec<(Id, Vec<String>)>,
    restart: Vec<(Id, bool)>,
    changed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettlePhase {
    Prune,
    Check,
}

/// What the plan of a step decided.
enum Next {
    ModeRun(super::units::PendingRun),
    NewSettle(Settle),
    Settle,
    Restart(usize),
    ToStart(Id),
    Delivery(Box<super::units::Delivery>, CallContext),
}

/// The recipes' task: the runners, the clocks and what a unit in progress needs.
pub struct RecipeTask {
    pub(crate) runners: RecipeRunners,
    clocks: TaskClocks,
    meter: Option<&'static LoadMeter>,
    /// Time spent in calls since the last rest, on the script clock (a burst).
    burst_ms: u64,
    /// The instances ticked at a given monotonic time (handle, time), at most one per running
    /// instance: a tick is made once per instant, so a recipe whose deadline does not move cannot
    /// hold the task. In the task itself, no heap.
    ticked: [(u32, u64); MAX_INSTANCES],
    ticked_len: usize,
    settle: Option<SettleRun>,
}

impl RecipeTask {
    pub fn new(
        runners: RecipeRunners,
        clocks: TaskClocks,
        meter: Option<&'static LoadMeter>,
    ) -> Self {
        RecipeTask {
            runners,
            clocks,
            meter,
            burst_ms: 0,
            ticked: [(u32::MAX, 0); MAX_INSTANCES],
            ticked_len: 0,
            settle: None,
        }
    }

    /// The runners, the task taken apart (a test that builds a task of its own around them).
    pub fn into_runners(self) -> RecipeRunners {
        self.runners
    }

    /// True while a settle is in progress (its sub-units run one a step).
    pub fn settling(&self) -> bool {
        self.settle.is_some()
    }

    /// The runners, for a job that loads, swaps or unloads (the task's thread only).
    pub fn runners_mut(&mut self) -> &mut RecipeRunners {
        &mut self.runners
    }

    pub fn runners(&self) -> &RecipeRunners {
        &self.runners
    }

    /// The monotonic clock now, in milliseconds.
    pub fn mono(&self) -> u64 {
        (self.clocks.mono)()
    }

    /// `(wall, mono)` now.
    pub(crate) fn now(&self) -> (u64, u64) {
        ((self.clocks.wall)(), (self.clocks.mono)())
    }

    // ---- The three phases' plumbing ----

    /// Runs `f` under the home lock, held for it only. What the engine side left for the runners
    /// is run first (the recipes live here, and a plan must see them as the engine does), and
    /// after (the instance a section stopped is forgotten by its recipe before anything else).
    pub(crate) fn locked<H: HomeAccess, R>(
        &mut self,
        home: &H,
        f: impl FnOnce(&mut Home) -> R,
    ) -> R {
        let mut f = Some(f);
        loop {
            let meter = self.meter;
            let out = home.with(|h| {
                let held = Instant::now();
                let record = |held: Instant| {
                    if let Some(meter) = meter {
                        meter.record_recipe_lock(held.elapsed());
                    }
                };
                if h.engine().has_cmds() {
                    let cmds = h.engine().take_cmds();
                    record(held);
                    return Err(cmds);
                }
                let Some(f) = f.take() else {
                    return Err(Vec::new());
                };
                let result = f(h);
                let cmds = h.engine().take_cmds();
                h.recipes_synced();
                record(held);
                Ok((result, cmds))
            });
            match out {
                Err(cmds) => self.runners.run_cmds(cmds),
                Ok((result, cmds)) => {
                    if !cmds.is_empty() {
                        self.runners.run_cmds(cmds);
                    }
                    return result;
                }
            }
        }
    }

    /// One call into a recipe, with no lock held: the recipe and a `LockedHost` for it. The answer
    /// (`None` when the runners hold no recipe there) and the lines the recipe logged. The call's
    /// time goes to the meter and to the burst.
    fn call<H: HomeAccess, R>(
        &mut self,
        home: &H,
        provider: usize,
        names: &RecipeName,
        instance: Id,
        ctx: &CallContext,
        f: impl FnOnce(&mut dyn Recipe, &dyn Host) -> R,
    ) -> (Option<R>, Vec<(Level, String)>) {
        let host = LockedHost::new(home, instance, names, ctx, self.meter);
        let began = Instant::now();
        let clock_began = self.runners.clock.as_ref().map(|clock| clock());
        let out = self
            .runners
            .slots
            .get_mut(provider)
            .and_then(|slot| slot.recipe.as_mut())
            .map(|recipe| f(recipe.as_mut(), &host));
        if let Some(meter) = self.meter {
            meter.record_recipe_call(began.elapsed());
        }
        if let (Some(clock), Some(from)) = (self.runners.clock.as_ref(), clock_began) {
            self.burst_ms = self.burst_ms.saturating_add(clock().saturating_sub(from));
        }
        let lines = host.take_lines();
        (out, lines)
    }

    /// A question to a recipe that is no call into its code (when is the instance next due: read
    /// from the book): no time kept, no burst, no host reads. `None` when the runners hold no
    /// recipe there.
    fn ask<R>(
        &self,
        provider: usize,
        host: &dyn Host,
        f: impl FnOnce(&dyn Recipe, &dyn Host) -> R,
    ) -> Option<R> {
        self.runners
            .slots
            .get(provider)
            .and_then(|slot| slot.recipe.as_ref())
            .map(|recipe| f(recipe.as_ref(), host))
    }

    /// A stretch of the task's own work with no lock held (a load, a rebuild): counted as a call.
    pub(crate) fn timed<R>(&mut self, f: impl FnOnce(&mut RecipeRunners) -> R) -> R {
        let began = Instant::now();
        let clock_began = self.runners.clock.as_ref().map(|clock| clock());
        let out = f(&mut self.runners);
        if let Some(meter) = self.meter {
            meter.record_recipe_call(began.elapsed());
        }
        if let (Some(clock), Some(from)) = (self.runners.clock.as_ref(), clock_began) {
            self.burst_ms = self.burst_ms.saturating_add(clock().saturating_sub(from));
        }
        out
    }

    // ---- Starting ----

    /// Starts the instance `id`: the recipe validates and starts it (plan, call, apply). See
    /// `RecipeEngine::apply_start` for what a failure is.
    pub(crate) fn start_slot<H: HomeAccess>(
        &mut self,
        home: &H,
        id: Id,
        failed: &str,
        tell_error: bool,
    ) -> Result<(), RecipeError> {
        let (wall, mono) = self.now();
        let (plan, ctx) = self.locked(home, |h| {
            (h.engine().plan_start(id), h.call_context(mono, wall))
        });
        match plan {
            StartPlan::Gone => Ok(()),
            StartPlan::Refused(error) => self.locked(home, |h| {
                h.engine().apply_start(
                    id,
                    None,
                    Err(error),
                    Vec::new(),
                    wall,
                    mono,
                    failed,
                    tell_error,
                )
            }),
            StartPlan::Call(start) => {
                let call = start.call.clone();
                let (out, lines) = self.call(
                    home,
                    call.provider,
                    &call.names,
                    id,
                    &ctx,
                    |recipe, host| {
                        let kept = start.restored.as_deref().unwrap_or(super::NO_STATE);
                        recipe
                            .start_with_state(
                                host,
                                call.handle,
                                &start.params,
                                Clock { mono, wall },
                                kept,
                            )
                            .map(|update| (update, recipe.state_source(call.handle)))
                    },
                );
                let result = out.unwrap_or_else(|| Err(RecipeError::recipe("failed")));
                // Without a clock: whether the instance has a time of day timer, to say so.
                let unset = wall < CLOCK_SET_AFTER_MS && result.is_ok();
                let timed = unset && {
                    let host = LockedHost::new(home, id, &call.names, &ctx, None);
                    let deadline = self.ask(call.provider, &host, |recipe, host| {
                        recipe.next_deadline(host, call.handle)
                    });
                    matches!(deadline, Some(Deadline::At { wall: Some(_), .. }))
                };
                self.locked(home, |h| {
                    let engine = h.engine();
                    let applied = engine.apply_start(
                        id,
                        Some(&call),
                        result,
                        lines,
                        wall,
                        mono,
                        failed,
                        tell_error,
                    );
                    if unset && applied.is_ok() {
                        engine.note_no_clock(id, timed, wall);
                    }
                    applied
                })
            }
        }
    }

    /// Starts every enabled instance that is not running: the boot's start, after the home was
    /// loaded. An unknown recipe or oversized parameters are kept and stay stopped. The zones are
    /// computed first, so that an instance starts from the motion and luminosity as they are.
    pub fn start_all<H: HomeAccess>(&mut self, home: &H) {
        let (wall, _) = self.now();
        let ids = self.locked(home, |h| {
            h.recompute(wall);
            h.engine().plan_start_all(wall)
        });
        for id in ids {
            // A restore that fails is only logged: no `error` event (Sowel's `init`).
            let _ = self.start_slot(home, id, "Failed to restore", false);
        }
        self.publish();
    }

    /// Starts the enabled instances of a recipe that are not running (kept while it was absent, or
    /// stopped for an update), in creation order, each with its settings.
    pub fn start_recipe_instances<H: HomeAccess>(
        &mut self,
        home: &H,
        recipe_id: &str,
        failed: &str,
    ) {
        let ids = self.locked(home, |h| h.engine().startable_of(recipe_id));
        for id in ids {
            let _ = self.start_slot(home, id, failed, false);
        }
        self.locked(home, |h| h.engine().started_some());
        self.publish();
    }

    /// Publishes the runners' figures (after a unit that changed them).
    pub fn publish(&self) {
        self.runners.publish();
    }

    // ---- Validating ----

    /// Checks the params of an instance's recipe with the recipe's messages (plan, call).
    pub(crate) fn validate<H: HomeAccess>(
        &mut self,
        home: &H,
        recipe_id: &str,
        instance: Id,
        params: &Value,
    ) -> Result<(), RecipeError> {
        let (wall, mono) = self.now();
        let (plan, ctx) = self.locked(home, |h| {
            (
                h.engine().plan_validate(recipe_id),
                h.call_context(mono, wall),
            )
        });
        match plan {
            ValidatePlan::Refused(error) => Err(error),
            ValidatePlan::Call(call) => {
                let (out, _) = self.call(
                    home,
                    call.provider,
                    &call.names,
                    instance,
                    &ctx,
                    |recipe, host| recipe.validate(host, params),
                );
                out.unwrap_or_else(|| Err(RecipeError::recipe("failed")))
            }
        }
    }

    /// Validates an instance's params text for its recipe.
    fn validate_text<H: HomeAccess>(
        &mut self,
        home: &H,
        recipe_id: &str,
        instance: Id,
        text: &str,
    ) -> Result<(), RecipeError> {
        let value = serde_json::from_str::<Value>(text)
            .map_err(|e| RecipeError::instance(format!("params are not JSON: {e}")))?;
        self.validate(home, recipe_id, instance, &value)
    }

    // ---- Script recipes: failure and return (spec 041, R3.5, R3.6) ----

    /// Makes a failed script recipe's runtime again and leaves its enabled instances waiting to
    /// start. `auto` is the return by itself (counted in the 3 of 24 hours); otherwise a person's
    /// action. The reason when the runtime cannot be made.
    fn restart_script<H: HomeAccess>(
        &mut self,
        home: &H,
        provider: usize,
        auto: bool,
    ) -> Result<(), String> {
        let (wall, mono) = self.now();
        if !self.locked(home, |h| h.engine().plan_restart(provider, mono, auto)) {
            return Ok(());
        }
        let rebuilt = self.timed(|runners| runners.rebuild(provider));
        self.locked(home, |h| {
            h.engine()
                .apply_restart(provider, rebuilt, wall, mono, auto)
        })
    }

    /// A person's action on a recipe whose script failed: its runtime is made again at once and
    /// its enabled instances start; 500 `Script recipe failed: <reason>` when it fails again.
    fn revive<H: HomeAccess>(&mut self, home: &H, provider: usize) -> Outcome<()> {
        if !self.locked(home, |h| h.engine().is_failed(provider)) {
            return Ok(());
        }
        let restarted = self.restart_script(home, provider, false);
        while let Some(id) = self.locked(home, |h| h.engine().next_to_start()) {
            let _ = self.start_slot(home, id, "Failed to restart", false);
        }
        self.locked(home, |h| h.engine().started_some());
        restarted.map_err(|reason| Failure::new(500, format!("Script recipe failed: {reason}")))?;
        match self.locked(home, |h| h.engine().failure_of(provider)) {
            None => Ok(()),
            Some(reason) => Err(Failure::new(500, format!("Script recipe failed: {reason}"))),
        }
    }

    /// The failure a validation that went wrong is (400, or 500 with the recipe failed).
    fn validation_failed<H: HomeAccess>(
        &mut self,
        home: &H,
        recipe_id: &str,
        error: RecipeError,
    ) -> Failure {
        let (wall, mono) = self.now();
        self.locked(home, |h| {
            h.engine().validation_failure(recipe_id, error, wall, mono)
        })
    }

    // ---- The writes ----

    /// Creates an instance (enabled) and starts it: 404 `Recipe not found: <id>`, 400 for too
    /// many instances, params too large, too deeply nested or invalid. A failure to start is only
    /// logged.
    pub fn create<H: HomeAccess>(
        &mut self,
        home: &H,
        recipe_id: &str,
        params: Value,
        id: Id,
    ) -> Outcome<super::RecipeInstance> {
        let (wall, _) = self.now();
        let provider = self.locked(home, |h| h.engine().create_provider(recipe_id))?;
        // A person's action brings a failed script recipe back, with its other instances.
        self.revive(home, provider)?;
        let text = self.locked(home, |h| {
            h.engine().create_checks(provider, recipe_id, &params)
        })?;
        if let Err(error) = self.validate(home, recipe_id, id, &params) {
            return Err(self.validation_failed(home, recipe_id, error));
        }
        drop(params);
        let instance = self.locked(home, |h| {
            h.engine().commit_create(recipe_id, id, text, wall)
        });
        // A failure to start is only logged and told: the instance is created. A script recipe
        // that fails at once is 500, and the instance is not kept.
        let started = self.start_slot(home, id, "Failed to start", true);
        if let Err(error) = started
            && error.kind == ErrorKind::Recipe
        {
            self.locked(home, |h| h.engine().rollback_create(id));
            return Err(Failure::new(
                500,
                format!("Script recipe failed: {}", error.message),
            ));
        }
        self.locked(home, |h| {
            h.engine().compacted();
            h.mark_recipes_changed();
        });
        Ok(instance)
    }

    /// Replaces the parameters: validated first (the running instance is untouched when they are
    /// refused), then the instance is stopped, saved, and started again if it is enabled.
    pub fn update<H: HomeAccess>(
        &mut self,
        home: &H,
        id: &str,
        params: Value,
    ) -> Outcome<super::RecipeInstance> {
        let (instance_id, recipe_id, provider) =
            self.locked(home, |h| h.engine().update_target(id))?;
        self.revive(home, provider)?;
        let text = super::params_text(&params)
            .ok_or_else(|| Failure::new(400, "Invalid params: params too large"))
            .and_then(|text| super::check_depth(&params).map(|()| text))?;
        if let Err(error) = self.validate(home, &recipe_id, instance_id, &params) {
            return Err(self.validation_failed(home, &recipe_id, error));
        }
        drop(params);
        let (instance, enabled) =
            self.locked(home, |h| h.engine().commit_update(instance_id, text))?;
        if enabled {
            // A restart that fails is only logged (Sowel emits no error event here); a script
            // recipe that fails at once is 500, the new settings kept.
            let restarted = self.start_slot(home, instance_id, "Failed to restart", false);
            if let Err(error) = restarted
                && error.kind == ErrorKind::Recipe
            {
                self.locked(home, |h| {
                    h.engine().compacted();
                    h.mark_recipes_changed();
                });
                return Err(Failure::new(
                    500,
                    format!("Script recipe failed: {}", error.message),
                ));
            }
        }
        self.locked(home, |h| {
            h.engine().compacted();
            h.mark_recipes_changed();
        });
        Ok(instance)
    }

    /// Stops an instance, forgets it and its log.
    pub fn delete<H: HomeAccess>(&mut self, home: &H, id: &str) -> Outcome<()> {
        self.locked(home, |h| {
            h.engine().delete(id)?;
            h.mark_recipes_changed();
            Ok(())
        })
    }

    /// Enables or disables an instance. Enabling one that is enabled already does nothing;
    /// otherwise it starts (a failure is only logged), and disabling stops it. True when the
    /// instance changed.
    pub fn set_enabled<H: HomeAccess>(
        &mut self,
        home: &H,
        id: &str,
        enabled: bool,
    ) -> Outcome<bool> {
        let (instance, provider, now_enabled) =
            self.locked(home, |h| h.engine().enable_target(id))?;
        if now_enabled == enabled {
            // A person's action on an enabled instance whose script recipe failed brings the
            // recipe back and starts its instances.
            if enabled
                && let Some(provider) = provider
                && self.locked(home, |h| h.engine().is_failed(provider))
            {
                self.revive(home, provider)?;
                self.locked(home, |h| h.mark_recipes_changed());
                return Ok(true);
            }
            return Ok(false);
        }
        if enabled && let Some(provider) = provider {
            self.revive(home, provider)?;
        }
        // An instance that cannot run is not enabled (spec 024, R4.7; Sowel enables it).
        if enabled {
            let settings = self.locked(home, |h| h.engine().settings_of(instance));
            if let Some((recipe_id, params)) = settings
                && let Err(error) = self.validate_text(home, &recipe_id, instance, &params)
            {
                return Err(self.validation_failed(home, &recipe_id, error));
            }
        }
        self.locked(home, |h| h.engine().commit_enabled(instance, enabled));
        if enabled {
            // `started` came with the start; one that failed is told as a state change. A script
            // recipe that fails at once is 500, the instance enabled.
            match self.start_slot(home, instance, "Failed to start", false) {
                Ok(()) => {}
                Err(error) if error.kind == ErrorKind::Recipe => {
                    self.locked(home, |h| h.mark_recipes_changed());
                    return Err(Failure::new(
                        500,
                        format!("Script recipe failed: {}", error.message),
                    ));
                }
                Err(_) => self.locked(home, |h| h.engine().announce_changed(instance)),
            }
        }
        self.locked(home, |h| {
            h.engine().compacted();
            h.mark_recipes_changed();
        });
        Ok(true)
    }

    /// Runs an instance write and builds the answer: the status and body of the routes, as before
    /// the recipes left the home's lock.
    pub fn serve_write<H: HomeAccess>(&mut self, home: &H, ticket: RecipeWriteTicket) -> Response {
        let response = match ticket.op {
            WriteOp::Create {
                recipe_id,
                params,
                id,
            } => match self.create(home, &recipe_id, params, id) {
                Ok(instance) => json(201, &instance),
                Err(e) => failure(&e),
            },
            WriteOp::Update { id, params } => match self.update(home, &id, params) {
                Ok(instance) => json(200, &instance),
                Err(e) => failure(&e),
            },
            WriteOp::Delete { id } => match self.delete(home, &id) {
                Ok(()) => no_content(),
                Err(e) => failure(&e),
            },
            WriteOp::SetEnabled { id, enabled } => match self.set_enabled(home, &id, enabled) {
                Ok(_) => json(200, &serde_json::json!({ "success": true })),
                Err(e) => failure(&e),
            },
        };
        self.publish();
        response
    }

    /// A write of the home's own (a mode's action): run like an API write, nobody waits.
    fn serve_internal<H: HomeAccess>(&mut self, home: &H, write: InternalWrite) {
        let name = write.id.to_string();
        let mut results = Vec::new();
        if let Some(given) = &write.params {
            // The params the actions gave, over the instance's own now.
            let current = self.locked(home, |h| {
                h.engine()
                    .instances()
                    .find(|i| i.id == write.id)
                    .map(|i| i.params.to_string())
            });
            results.push(match current {
                None => Err(Failure::new(404, "Recipe instance not found")),
                Some(current) => {
                    let mut merged: serde_json::Map<String, Value> =
                        serde_json::from_str(&current).unwrap_or_default();
                    merged.extend(given.clone());
                    self.update(home, &name, Value::Object(merged)).map(|_| ())
                }
            });
        }
        if let Some(enabled) = write.enabled {
            results.push(self.set_enabled(home, &name, enabled).map(|_| ()));
        }
        for failure in results.into_iter().filter_map(Result::err) {
            log::warn!(
                "recipes: a mode's action was skipped: {} ({})",
                failure.message,
                failure.status
            );
        }
        self.publish();
    }

    // ---- Settling (spec 024, R4) ----

    /// Begins a settle after a change of the home: the instances of a deleted zone go with it, a
    /// deleted equipment leaves every instance's settings; the recipes' own pruning and the check
    /// of each enabled instance follow, one instance a step.
    fn begin_settle<H: HomeAccess>(&mut self, home: &H, change: Settle) {
        let (wall, _) = self.now();
        let (ids, pruned, changed) = self.locked(home, |h| {
            let mut changed = false;
            if let Some(zone) = change.zone {
                changed |= h.engine().settle_zone(zone);
            }
            let mut pruned = Vec::new();
            if let Some((gone, name)) = &change.equipment {
                let (list, did) = h.engine().settle_equipment(*gone, name, wall);
                pruned = list;
                changed |= did;
            }
            let ids: Vec<Id> = h.engine().instances().map(|i| i.id).collect();
            (ids, pruned, changed)
        });
        self.settle = Some(SettleRun {
            change,
            phase: SettlePhase::Prune,
            ids,
            next: 0,
            pruned,
            restart: Vec::new(),
            changed,
        });
    }

    /// One sub-unit of the settle in progress.
    fn settle_step<H: HomeAccess>(&mut self, home: &H) {
        let Some(mut run) = self.settle.take() else {
            return;
        };
        let (wall, mono) = self.now();
        match run.phase {
            SettlePhase::Prune => {
                let Some(id) = run.ids.get(run.next).copied() else {
                    run.phase = SettlePhase::Check;
                    run.next = 0;
                    self.settle = Some(run);
                    return;
                };
                run.next += 1;
                let pruned = run
                    .pruned
                    .iter()
                    .find(|(p, _)| *p == id)
                    .map(|(_, keys)| keys.clone())
                    .unwrap_or_default();
                let (plan, ctx) = self.locked(home, |h| {
                    (
                        h.engine().plan_prune(id, &run.change, pruned),
                        h.call_context(mono, wall),
                    )
                });
                if let Some(PruneCall { call, params, what }) = plan {
                    let (out, _) = self.call(
                        home,
                        call.provider,
                        &call.names,
                        id,
                        &ctx,
                        |recipe, host| recipe.prune(host, &params, &what),
                    );
                    if let Some(Some(pruned)) = out {
                        let restart =
                            self.locked(home, |h| h.engine().apply_prune(id, pruned, wall));
                        run.restart.push((id, restart));
                        run.changed = true;
                    }
                }
            }
            SettlePhase::Check => {
                let Some(id) = run.ids.get(run.next).copied() else {
                    let changed = run.changed;
                    self.locked(home, |h| {
                        h.engine().compacted();
                        if changed {
                            h.mark_recipes_changed();
                        }
                    });
                    return;
                };
                run.next += 1;
                let restart = run
                    .restart
                    .iter()
                    .find(|(p, _)| *p == id)
                    .is_some_and(|(_, restart)| *restart);
                if self.check_instance(home, id, restart) {
                    run.changed = true;
                }
            }
        }
        self.settle = Some(run);
    }

    /// 2, 3: an enabled instance is checked again, a running one that is kept is refreshed. True
    /// when something is to be written.
    fn check_instance<H: HomeAccess>(&mut self, home: &H, id: Id, restart: bool) -> bool {
        let (wall, mono) = self.now();
        let settings = self.locked(home, |h| {
            h.engine()
                .needs_check(id)
                .then(|| h.engine().settings_of(id))
                .flatten()
        });
        let Some((recipe_id, params)) = settings else {
            return false;
        };
        let checked = self.validate_text(home, &recipe_id, id, &params);
        let next = self.locked(home, |h| {
            h.engine().apply_check(id, checked, restart, wall, mono)
        });
        match next {
            Checked::Nothing => false,
            Checked::Disabled => true,
            Checked::Restart => {
                if let Err(error) = self.start_slot(home, id, "Failed to restart", false)
                    && error.kind == ErrorKind::Instance
                {
                    self.locked(home, |h| h.engine().disable_for(id, wall, &error.message));
                    return true;
                }
                false
            }
            Checked::Refresh => {
                self.refresh_instance(home, id);
                false
            }
        }
    }

    /// A running instance that is kept follows the home as it is now: its recipe takes again what
    /// it resolved from the home (plan, call, apply).
    fn refresh_instance<H: HomeAccess>(&mut self, home: &H, id: Id) {
        let (wall, mono) = self.now();
        let (plan, ctx) = self.locked(home, |h| {
            (h.engine().plan_refresh(id), h.call_context(mono, wall))
        });
        let Some(refresh) = plan else {
            return;
        };
        let call = refresh.call.clone();
        let (out, lines) = self.call(
            home,
            call.provider,
            &call.names,
            id,
            &ctx,
            |recipe, host| recipe.refresh(host, call.handle, &refresh.params),
        );
        let Some(result) = out else {
            return;
        };
        self.locked(home, |h| {
            h.engine().apply_refresh(&call, result, lines, wall, mono);
        });
    }

    // ---- The step ----

    /// Does one unit of work. See the module's order of units.
    pub fn step<H: HomeAccess>(&mut self, home: &H) -> Step {
        let (wall, mono) = self.now();
        let settling = self.settle.is_some();
        let next = self.locked(home, |h| {
            // The home's own writes first, before the events are taken (the first unit, (a)).
            if let Some(run) = h.engine().next_pending_run() {
                return Some(Next::ModeRun(run));
            }
            if settling {
                return Some(Next::Settle);
            }
            if let Some(change) = h.engine().next_settle() {
                return Some(Next::NewSettle(change));
            }
            if let Some(provider) = h.engine().due_restart(mono) {
                return Some(Next::Restart(provider));
            }
            if let Some(id) = h.engine().next_to_start() {
                return Some(Next::ToStart(id));
            }
            // The events waiting go to the deliveries, the last of the units (d).
            h.feed_recipes();
            if let Some(delivery) = h.engine().plan_delivery() {
                let ctx = h.call_context(mono, wall);
                return Some(Next::Delivery(Box::new(delivery), ctx));
            }
            None
        });
        match next {
            Some(Next::ModeRun(run)) => {
                // The mode's impacts are read now, under the lock, as the request did: the
                // actions of the run come out merged per instance.
                let (wall, _) = self.now();
                let writes = match run {
                    super::units::PendingRun::Mode(run) => {
                        self.locked(home, |h| h.mode_recipe_writes(run, wall))
                    }
                    #[cfg(test)]
                    super::units::PendingRun::Direct(write) => vec![write],
                };
                for write in writes {
                    self.serve_internal(home, write);
                }
            }
            Some(Next::NewSettle(change)) => {
                self.begin_settle(home, change);
                self.settle_step(home);
            }
            Some(Next::Settle) => self.settle_step(home),
            Some(Next::Restart(provider)) => {
                // A runtime that cannot be made is logged; the next try is a minute later.
                let _ = self.restart_script(home, provider, true);
            }
            Some(Next::ToStart(id)) => {
                let _ = self.start_slot(home, id, "Failed to restart", false);
            }
            Some(Next::Delivery(delivery, ctx)) => {
                let call = delivery.call.clone();
                let (out, lines) = self.call(
                    home,
                    call.provider,
                    &call.names,
                    call.id,
                    &ctx,
                    |recipe, host| {
                        recipe.on_event(host, call.handle, &delivery.event, Clock { mono, wall })
                    },
                );
                let result = out.unwrap_or(Ok(None));
                self.locked(home, |h| {
                    h.engine().apply_call(&call, result, lines, wall, mono)
                });
            }
            None => match self.timers(home) {
                Step::Worked => {}
                idle => {
                    self.burst_ms = 0;
                    self.publish();
                    return idle;
                }
            },
        }
        self.publish();
        if self.burst_ms >= SCRIPT_TURN_LIMIT_MS {
            self.burst_ms = 0;
            return Step::Yield;
        }
        Step::Worked
    }

    /// True when the instance was ticked at this instant already.
    fn ticked_at(&self, handle: u32, mono: u64) -> bool {
        self.ticked[..self.ticked_len].contains(&(handle, mono))
    }

    /// Keeps the ticks of the instances `keep` says run.
    fn forget_ticks(&mut self, keep: impl Fn(u32) -> bool) {
        let mut kept = 0;
        for i in 0..self.ticked_len {
            if keep(self.ticked[i].0) {
                self.ticked[kept] = self.ticked[i];
                kept += 1;
            }
        }
        self.ticked_len = kept;
    }

    /// Notes a tick (room for one per instance: at most `MAX_INSTANCES` run).
    fn note_tick(&mut self, handle: u32, mono: u64) {
        if self.ticked_len < MAX_INSTANCES {
            self.ticked[self.ticked_len] = (handle, mono);
            self.ticked_len += 1;
        }
    }

    /// (e) The timers that are due fire: a script instance is called only when its deadline is
    /// due. `Idle` with the earliest time anything is due when none is.
    fn timers<H: HomeAccess>(&mut self, home: &H) -> Step {
        let (wall, mono) = self.now();
        let (plans, ctx, restart_at) = self.locked(home, |h| {
            (
                h.engine().running_plans(),
                h.call_context(mono, wall),
                h.engine().next_restart_at(),
            )
        });
        let mut until = mono.saturating_add(IDLE_MAX_MS);
        if let Some(at) = restart_at {
            until = until.min(at.max(mono.saturating_add(1)));
        }
        self.forget_ticks(|handle| plans.iter().any(|plan| plan.handle == handle));
        for plan in plans {
            let handle = plan.handle;
            let host = LockedHost::new(home, plan.id, &plan.names, &ctx, None);
            let deadline = self
                .ask(plan.provider, &host, |recipe, host| {
                    recipe.next_deadline(host, handle)
                })
                .unwrap_or(Deadline::Never);
            let due = deadline.is_due(Clock { mono, wall });
            if due && !self.ticked_at(handle, mono) {
                self.tick_instance(home, &plan, &ctx, wall, mono);
                return Step::Worked;
            }
            match deadline {
                Deadline::Never => {}
                Deadline::EveryTurn => until = until.min(mono.saturating_add(1)),
                Deadline::At {
                    mono: at,
                    wall: at_wall,
                } => {
                    if let Some(at) = at {
                        until = until.min(at.max(mono.saturating_add(1)));
                    }
                    if let Some(at_wall) = at_wall {
                        let in_ms = at_wall.saturating_sub(wall).max(1);
                        until = until.min(mono.saturating_add(in_ms));
                    }
                }
            }
        }
        Step::Idle { until }
    }

    fn tick_instance<H: HomeAccess>(
        &mut self,
        home: &H,
        plan: &CallPlan,
        ctx: &CallContext,
        wall: u64,
        mono: u64,
    ) {
        self.forget_ticks(|handle| handle != plan.handle);
        self.note_tick(plan.handle, mono);
        let handle = plan.handle;
        let (out, lines) = self.call(
            home,
            plan.provider,
            &plan.names,
            plan.id,
            ctx,
            |recipe, host| recipe.tick(host, handle, Clock { mono, wall }),
        );
        let result = out.unwrap_or(Ok(None));
        self.locked(home, |h| {
            h.engine().apply_call(plan, result, lines, wall, mono)
        });
    }

    /// Runs units until the task is idle or has run a burst, at most `INLINE_UNITS_PER_TURN`: the
    /// driver of the tests and of the CLI.
    pub fn step_all<H: HomeAccess>(&mut self, home: &H) {
        for _ in 0..INLINE_UNITS_PER_TURN {
            match self.step(home) {
                Step::Worked => {}
                Step::Yield | Step::Idle { .. } => return,
            }
        }
    }
}

// ---- The writes' tickets ----

/// An instance write, checked under the gate and parsed, to be run by the recipes task with the
/// home lock released (`Reply::RecipeWrite`).
#[derive(Debug)]
pub struct RecipeWriteTicket {
    op: WriteOp,
}

#[derive(Debug)]
enum WriteOp {
    Create {
        recipe_id: String,
        params: Value,
        id: Id,
    },
    Update {
        id: String,
        params: Value,
    },
    Delete {
        id: String,
    },
    SetEnabled {
        id: String,
        enabled: bool,
    },
}

impl RecipeWriteTicket {
    /// `POST /recipe-instances`.
    pub fn create(recipe_id: String, params: Value, id: Id) -> Self {
        RecipeWriteTicket {
            op: WriteOp::Create {
                recipe_id,
                params,
                id,
            },
        }
    }

    /// `PUT /recipe-instances/:id`.
    pub fn update(id: String, params: Value) -> Self {
        RecipeWriteTicket {
            op: WriteOp::Update { id, params },
        }
    }

    /// `DELETE /recipe-instances/:id`.
    pub fn delete(id: String) -> Self {
        RecipeWriteTicket {
            op: WriteOp::Delete { id },
        }
    }

    /// `POST /recipe-instances/:id/enable` and `/disable`.
    pub fn set_enabled(id: String, enabled: bool) -> Self {
        RecipeWriteTicket {
            op: WriteOp::SetEnabled { id, enabled },
        }
    }
}

// ---- The inbox ----

#[derive(Default)]
struct Inbox {
    /// The doorbell: something may be waiting.
    rung: bool,
    /// The instance write waiting to be taken, one at most.
    write: Option<RecipeWriteTicket>,
    /// The load step waiting to be taken, one at most.
    #[cfg(feature = "script-recipes")]
    job: Option<LoadStep>,
    /// The answer of the load step taken, one at most.
    #[cfg(feature = "script-recipes")]
    job_answer: Option<LoadAnswer>,
    /// The answer of the write taken, one at most (one write in flight at a time).
    answer: Option<Response>,
    /// The task ran its first unit (the boot's start of the instances).
    started: bool,
    /// The task's thread is serving.
    alive: bool,
    /// The task is asked to end.
    stop: bool,
}

struct InboxCell {
    state: Mutex<Inbox>,
    wake: Condvar,
    /// One instance write at a time: held by the thread that waits for its answer.
    write_gate: Mutex<()>,
    /// One load step at a time.
    job_gate: Mutex<()>,
}

/// Where the task's callers and the task meet (spec 099, R3): a doorbell, the write slot, the job
/// slot and their answers. Made once, at start; nothing in it grows.
#[derive(Clone)]
pub struct TaskInbox(Arc<InboxCell>);

impl Default for TaskInbox {
    fn default() -> Self {
        TaskInbox::new()
    }
}

fn locked_inbox(cell: &InboxCell) -> MutexGuard<'_, Inbox> {
    cell.state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl TaskInbox {
    pub fn new() -> Self {
        TaskInbox(Arc::new(InboxCell {
            state: Mutex::new(Inbox::default()),
            wake: Condvar::new(),
            write_gate: Mutex::new(()),
            job_gate: Mutex::new(()),
        }))
    }

    /// Rings the doorbell: something may be waiting. A flag already set stays set.
    pub fn ring(&self) {
        let mut inbox = locked_inbox(&self.0);
        inbox.rung = true;
        self.0.wake.notify_all();
    }

    /// Asks the task to end after the unit in progress.
    pub fn stop(&self) {
        let mut inbox = locked_inbox(&self.0);
        inbox.stop = true;
        self.0.wake.notify_all();
    }

    /// True while the task's thread serves.
    pub fn alive(&self) -> bool {
        locked_inbox(&self.0).alive
    }

    /// True when the task runs and the doorbell is rung and not yet answered, or a write or a job
    /// waits: what the box's liveness counter reads at any moment (a thread parked on an idle box
    /// leaves the bell rung, the engine rings it at each turn). False when the task never started
    /// (its thread could not be made: the box runs without recipes, nobody answers the bell and
    /// the watch must not take it for a stuck thread).
    pub fn unanswered(&self) -> bool {
        let alive = locked_inbox(&self.0).alive;
        alive && (locked_inbox(&self.0).rung || self.pending())
    }

    /// True when a write or a job waits to be taken.
    pub fn pending(&self) -> bool {
        let inbox = locked_inbox(&self.0);
        #[cfg(feature = "script-recipes")]
        let job = inbox.job.is_some();
        #[cfg(not(feature = "script-recipes"))]
        let job = false;
        inbox.write.is_some() || job
    }

    /// Waits until the task's thread has ended (after `stop`), at most `limit`; true when it has.
    pub fn wait_ended(&self, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        let mut inbox = locked_inbox(&self.0);
        while inbox.alive {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            inbox = self
                .0
                .wake
                .wait_timeout(inbox, left.min(Duration::from_millis(50)))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    /// Waits until the task ran its first unit (the start of the instances), at most `limit`;
    /// true when it did.
    pub fn wait_started(&self, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        let mut inbox = locked_inbox(&self.0);
        while !inbox.started {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() || !inbox.alive && Instant::now() > end {
                return false;
            }
            inbox = self
                .0
                .wake
                .wait_timeout(inbox, left.min(Duration::from_millis(50)))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    // The callers' side.

    /// Hands an instance write to the task and waits for its answer. The bound `limit` covers the
    /// wait to be taken only: past it the ticket is withdrawn and the answer is 503 `Recipes busy`,
    /// nothing was done. Once taken, the wait has no bound of its own: the write's chain does.
    pub fn submit_write(&self, ticket: RecipeWriteTicket, limit: Duration) -> Response {
        let busy = || error(503, "Recipes busy");
        // One write at a time: the second waits here, within its own bound.
        let deadline = Instant::now() + limit;
        let gate = loop {
            match self.0.write_gate.try_lock() {
                Ok(gate) => break gate,
                Err(std::sync::TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    if Instant::now() >= deadline {
                        return busy();
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        };
        let mut inbox = locked_inbox(&self.0);
        if !inbox.alive {
            return busy();
        }
        inbox.answer = None;
        inbox.write = Some(ticket);
        inbox.rung = true;
        self.0.wake.notify_all();
        // To be taken, within the bound.
        while inbox.write.is_some() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || !inbox.alive {
                inbox.write = None;
                return busy();
            }
            inbox = self
                .0
                .wake
                .wait_timeout(inbox, left.min(Duration::from_millis(50)))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        // Taken: wait for the answer.
        let response = loop {
            if let Some(response) = inbox.answer.take() {
                break response;
            }
            if !inbox.alive {
                break busy();
            }
            inbox = self
                .0
                .wake
                .wait_timeout(inbox, Duration::from_millis(50))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        };
        drop(inbox);
        drop(gate);
        response
    }

    /// Runs a step of a recipe job on the task's thread and waits for its answer. `None` when the
    /// task does not run (or ended before answering): the step then has no result.
    #[cfg(feature = "script-recipes")]
    pub fn run_step(&self, step: LoadStep) -> Option<LoadAnswer> {
        let _gate = self
            .0
            .job_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut inbox = locked_inbox(&self.0);
        if !inbox.alive {
            return None;
        }
        inbox.job_answer = None;
        inbox.job = Some(step);
        inbox.rung = true;
        self.0.wake.notify_all();
        loop {
            if let Some(answer) = inbox.job_answer.take() {
                return Some(answer);
            }
            if !inbox.alive {
                // Never taken and nobody will take it, or taken by a thread that ended.
                inbox.job = None;
                return None;
            }
            inbox = self
                .0
                .wake
                .wait_timeout(inbox, Duration::from_millis(50))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    // The task's side.

    fn take_write(&self) -> Option<RecipeWriteTicket> {
        let mut inbox = locked_inbox(&self.0);
        let ticket = inbox.write.take();
        if ticket.is_some() {
            // The worker waiting to be taken sees it taken.
            self.0.wake.notify_all();
        }
        ticket
    }

    fn answer(&self, response: Response) {
        let mut inbox = locked_inbox(&self.0);
        inbox.answer = Some(response);
        self.0.wake.notify_all();
    }

    #[cfg(feature = "script-recipes")]
    fn take_job(&self) -> Option<LoadStep> {
        locked_inbox(&self.0).job.take()
    }

    #[cfg(feature = "script-recipes")]
    fn job_answer(&self, answer: LoadAnswer) {
        let mut inbox = locked_inbox(&self.0);
        inbox.job_answer = Some(answer);
        self.0.wake.notify_all();
    }

    fn started(&self) {
        let mut inbox = locked_inbox(&self.0);
        inbox.started = true;
        self.0.wake.notify_all();
    }

    fn set_alive(&self, alive: bool) {
        let mut inbox = locked_inbox(&self.0);
        inbox.alive = alive;
        self.0.wake.notify_all();
    }

    fn stopped(&self) -> bool {
        locked_inbox(&self.0).stop
    }

    /// Sleeps until the doorbell, a write, a job or a stop, at most `limit`; the bell is cleared.
    fn wait(&self, limit: Duration) {
        let mut inbox = locked_inbox(&self.0);
        #[cfg(feature = "script-recipes")]
        let job = inbox.job.is_some();
        #[cfg(not(feature = "script-recipes"))]
        let job = false;
        if !(inbox.rung || inbox.write.is_some() || job || inbox.stop) {
            inbox = self
                .0
                .wake
                .wait_timeout(inbox, limit)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        inbox.rung = false;
    }
}

/// The bound of `submit_write`, as a duration.
pub fn write_wait() -> Duration {
    Duration::from_millis(RECIPE_WRITE_WAIT_MS)
}

/// Runs the recipes' task on the calling thread until `inbox.stop()`: the boot's start of the
/// instances first (the boot waits for it), then, before each unit, the write and the job waiting.
/// `speed` divides the waits (the host's `--speed`), `tick` is the rest after a burst, `on_turn` is
/// told when a unit may be in progress (`true`, before each unit: a unit that hangs leaves it set)
/// and when the task waits with nothing to do (`false`, just before the wait): the box's liveness
/// counter reads it with `TaskInbox::unanswered`.
pub fn serve<H: HomeAccess>(
    task: &mut RecipeTask,
    home: &H,
    inbox: &TaskInbox,
    speed: u64,
    tick: Duration,
    on_turn: &mut dyn FnMut(bool),
) {
    struct Alive<'a>(&'a TaskInbox);
    impl Drop for Alive<'_> {
        fn drop(&mut self) {
            self.0.set_alive(false);
        }
    }
    inbox.set_alive(true);
    let _alive = Alive(inbox);
    task.start_all(home);
    inbox.started();
    while !inbox.stopped() {
        on_turn(true);
        if let Some(ticket) = inbox.take_write() {
            let response = task.serve_write(home, ticket);
            inbox.answer(response);
            continue;
        }
        #[cfg(feature = "script-recipes")]
        if let Some(step) = inbox.take_job() {
            let answer = super::script::steps::run_step(task, home, step);
            inbox.job_answer(answer);
            continue;
        }
        match task.step(home) {
            Step::Worked => {}
            Step::Yield => std::thread::sleep(tick),
            Step::Idle { until } => {
                on_turn(false);
                let ms = until.saturating_sub(task.mono()).min(IDLE_MAX_MS);
                inbox.wait(Duration::from_millis((ms / speed.max(1)).max(1)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::recipes::units::InternalWrite;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use serde_json::json;
    use solite_recipe_sdk::{
        Change, Clock, Deadline, Event as SdkEvent, Host, ListenEntry, Pruned, Recipe, RecipeError,
        StateSource, Update,
    };

    use super::*;
    use crate::engine::{InlineRecipes, LoopRecipes};
    use crate::home::events::Event;
    use crate::recipes::locked_host::Exclusive;
    use crate::recipes::{
        MAX_CARRIED_EVENTS, MAX_PENDING_SETTLES, ScriptOrigin, ScriptSource, Settle,
    };

    type Log = Arc<Mutex<Vec<String>>>;
    type OnEvent = Box<dyn Fn(&dyn Host) + Send>;

    /// A recipe that logs its calls, moves a fake clock in a call and answers a deadline.
    struct Probe {
        name: &'static str,
        log: Log,
        clock: Arc<AtomicU64>,
        /// How far each event call moves `clock`, in milliseconds.
        call_ms: u64,
        /// The deadline the instance answers.
        deadline: Deadline,
        /// What an event call does besides logging.
        on_event: Option<OnEvent>,
    }

    impl Probe {
        fn new(name: &'static str, log: &Log, clock: &Arc<AtomicU64>) -> Probe {
            Probe {
                name,
                log: Arc::clone(log),
                clock: Arc::clone(clock),
                call_ms: 0,
                deadline: Deadline::Never,
                on_event: None,
            }
        }

        fn note(&self, line: impl Into<String>) {
            self.log.lock().unwrap().push(line.into());
        }
    }

    fn root() -> Vec<ListenEntry> {
        vec![ListenEntry::Zone {
            zone: crate::devices::Id::ROOT_ZONE.to_string(),
        }]
    }

    impl Recipe for Probe {
        fn info(&self) -> serde_json::Value {
            json!({"id": self.name, "name": self.name, "slots": []})
        }

        fn validate(&self, _: &dyn Host, params: &serde_json::Value) -> Result<(), RecipeError> {
            self.note(format!("validate {params}"));
            Ok(())
        }

        fn start(
            &mut self,
            _: &dyn Host,
            _: u32,
            _: &serde_json::Value,
            _: Clock,
        ) -> Result<Update, RecipeError> {
            self.note("start");
            Ok(Update {
                state: Some("{}".to_string()),
                listen: Some(root()),
            })
        }

        fn state(&self, _: u32) -> Option<String> {
            Some("{}".to_string())
        }

        fn state_source(&self, _: u32) -> Option<StateSource> {
            Some(Arc::new(|| Some("{}".to_string())))
        }

        fn stop(&mut self, _: u32) {
            self.note("stop");
        }

        fn on_event(
            &mut self,
            host: &dyn Host,
            _: u32,
            event: &SdkEvent,
            _: Clock,
        ) -> Result<Option<Update>, RecipeError> {
            let motion = matches!(event, SdkEvent::Zone { motion: true, .. });
            self.note(format!("event {motion}"));
            if let Some(extra) = &self.on_event {
                extra(host);
            }
            self.clock.fetch_add(self.call_ms, Ordering::SeqCst);
            Ok(None)
        }

        fn tick(&mut self, _: &dyn Host, _: u32, _: Clock) -> Result<Option<Update>, RecipeError> {
            self.note("tick");
            Ok(None)
        }

        fn next_deadline(&self, _: &dyn Host, _: u32) -> Deadline {
            self.deadline
        }

        fn refresh(
            &mut self,
            _: &dyn Host,
            _: u32,
            _: &serde_json::Value,
        ) -> Result<Update, RecipeError> {
            self.note("refresh");
            Ok(Update {
                state: None,
                listen: None,
            })
        }

        fn prune(&self, _: &dyn Host, _: &serde_json::Value, _: &Change) -> Option<Pruned> {
            self.note("prune");
            None
        }
    }

    fn zone_event(motion: bool) -> Event {
        Event::Zone {
            zone: crate::devices::Id::ROOT_ZONE,
            motion,
            luminosity: None,
        }
    }

    /// A home, a task whose clocks (and script clock) read `clock`, and the probe recipe `probe`
    /// loaded, with one running instance of it.
    fn world(
        probe: impl FnOnce(&Log, &Arc<AtomicU64>) -> Probe,
    ) -> (Home, RecipeTask, Log, Arc<AtomicU64>) {
        let log: Log = Arc::default();
        let clock = Arc::new(AtomicU64::new(1_000));
        let mut home = Home::new(1_795_252_323_120);
        let recipe = probe(&log, &clock);
        home.engine().add_plain(&recipe.info().to_string());
        let mut runners = RecipeRunners::for_engine(home.recipes());
        runners.push(Box::new(recipe), None);
        let read = Arc::clone(&clock);
        runners.clock = Some(Arc::new(move || read.load(Ordering::SeqCst)));
        let (wall, mono) = (Arc::clone(&clock), Arc::clone(&clock));
        let mut task = RecipeTask::new(
            runners,
            TaskClocks {
                wall: Arc::new(move || wall.load(Ordering::SeqCst)),
                mono: Arc::new(move || mono.load(Ordering::SeqCst)),
            },
            None,
        );
        let id = crate::devices::Id::from_random([7; 16]);
        task.create(&Exclusive::new(&mut home), "probe", json!({}), id)
            .unwrap();
        log.lock().unwrap().clear();
        (home, task, log, clock)
    }

    fn lines(log: &Log) -> Vec<String> {
        log.lock().unwrap().clone()
    }

    #[test]
    fn one_event_goes_to_the_instance_and_the_task_is_then_idle() {
        let (mut home, mut task, log, _) = world(|log, clock| Probe::new("probe", log, clock));
        home.engine().accept_events(vec![zone_event(true)]);
        let access = Exclusive::new(&mut home);
        assert_eq!(task.step(&access), Step::Worked);
        assert_eq!(lines(&log), ["event true"]);
        assert!(matches!(task.step(&access), Step::Idle { .. }));
    }

    #[test]
    fn no_lock_is_held_during_a_call() {
        let log: Log = Arc::default();
        let clock = Arc::new(AtomicU64::new(1_000));
        let mut home = Home::new(1_795_252_323_120);
        let home_cell = Arc::new(Mutex::new(Home::new(1)));
        let reached = Arc::new(AtomicU64::new(0));
        let mut probe = Probe::new("probe", &log, &clock);
        {
            let (cell, reached) = (Arc::clone(&home_cell), Arc::clone(&reached));
            probe.on_event = Some(Box::new(move |_| {
                // Another thread takes and releases the home's lock within 100 ms: it could not if
                // the task held it for the call.
                let (cell, reached) = (Arc::clone(&cell), Arc::clone(&reached));
                let (sent, got) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    drop(crate::devices::lock(&cell));
                    reached.fetch_add(1, Ordering::SeqCst);
                    let _ = sent.send(());
                });
                got.recv_timeout(Duration::from_secs(2)).unwrap();
            }));
        }
        home.engine().add_plain(&probe.info().to_string());
        let mut runners = RecipeRunners::for_engine(home.recipes());
        runners.push(Box::new(probe), None);
        let (wall, mono) = (Arc::clone(&clock), Arc::clone(&clock));
        let mut task = RecipeTask::new(
            runners,
            TaskClocks {
                wall: Arc::new(move || wall.load(Ordering::SeqCst)),
                mono: Arc::new(move || mono.load(Ordering::SeqCst)),
            },
            None,
        );
        *crate::devices::lock(&home_cell) = home;
        let access: &Mutex<Home> = &home_cell;
        let id = crate::devices::Id::from_random([7; 16]);
        task.create(access, "probe", json!({}), id).unwrap();
        crate::devices::lock(&home_cell)
            .engine()
            .accept_events(vec![zone_event(true)]);
        assert_eq!(task.step(access), Step::Worked);
        assert_eq!(
            reached.load(Ordering::SeqCst),
            1,
            "the other thread got the lock during the call"
        );
    }

    #[test]
    fn the_units_go_in_order_a_write_a_settle_a_restart_then_the_events() {
        let (mut home, mut task, log, clock) = world(|log, clock| Probe::new("probe", log, clock));
        // A script recipe that failed a minute ago: its restart is due.
        let dead_log = Arc::clone(&log);
        let dead_clock = Arc::clone(&clock);
        home.engine()
            .add_script(ScriptOrigin {
                source: ScriptSource::BuiltIn,
                info: Arc::from(r#"{"id":"dead","name":"dead","slots":[]}"#),
                limit: 0,
                declared: None,
            })
            .unwrap();
        task.runners.push(
            Box::new(Probe::new("dead", &log, &clock)),
            Some(Box::new(move || {
                dead_log.lock().unwrap().push("rebuild".to_string());
                Ok(Box::new(Probe::new("dead", &dead_log, &dead_clock)) as Box<dyn Recipe + Send>)
            })),
        );
        home.engine().fail_script(1, "test".into(), 1_000, 1_000);
        let id = home.recipes().instances().next().unwrap().id.to_string();
        clock.store(1_000 + 60_000, Ordering::SeqCst);
        // Waiting together: a write, a settle, two events (and the restart of `dead`).
        home.engine().request_direct(InternalWrite {
            id: crate::devices::Id::parse(&id).unwrap(),
            enabled: None,
            params: serde_json::from_str(r#"{"mark":"write"}"#).ok(),
        });
        home.engine().request_settle(Settle {
            equipment: Some((crate::devices::Id::from_random([9; 16]), "Gone".into())),
            zone: None,
        });
        home.engine()
            .accept_events(vec![zone_event(true), zone_event(false)]);
        let access = Exclusive::new(&mut home);
        task.step_all(&access);
        let seen: Vec<String> = lines(&log)
            .into_iter()
            .filter(|l| !l.starts_with("stop") && l != "start" && !l.starts_with("tick"))
            .collect();
        let at = |what: &str| {
            seen.iter()
                .position(|l| l.starts_with(what))
                .unwrap_or_else(|| panic!("{what} is missing: {seen:?}"))
        };
        assert!(
            at("validate {\"mark\":\"write\"}") < at("prune")
                && at("prune") < at("rebuild")
                && at("rebuild") < at("event true")
                && at("event true") < at("event false"),
            "{seen:?}"
        );
    }

    #[test]
    fn a_unit_that_hangs_leaves_the_task_told_busy() {
        // The box's liveness counter reads it (spec 099, R8). The unit hangs here on the home's
        // lock, held by the test: the last thing told must be `true`; with the flag set from the
        // previous turn's outcome it was `false` after any idle wait.
        let (home, mut task, _log, _) = world(|log, clock| Probe::new("probe", log, clock));
        let home = Mutex::new(home);
        let inbox = TaskInbox::new();
        let told: Mutex<Vec<bool>> = Mutex::default();
        let wait_for = |what: &dyn Fn(&[bool]) -> bool| {
            let end = std::time::Instant::now() + Duration::from_secs(10);
            while !what(&told.lock().unwrap()) {
                assert!(
                    std::time::Instant::now() < end,
                    "{:?}",
                    told.lock().unwrap()
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        std::thread::scope(|scope| {
            scope.spawn(|| {
                serve(
                    &mut task,
                    &home,
                    &inbox,
                    1,
                    Duration::from_millis(1),
                    &mut |busy| {
                        told.lock().unwrap().push(busy);
                    },
                );
            });
            wait_for(&|t| t.contains(&false));
            let held = home.lock().unwrap();
            let before = told.lock().unwrap().len();
            inbox.ring();
            // The task wakes, tells it starts a unit, and hangs on the lock.
            wait_for(&|t| t.len() > before);
            std::thread::sleep(Duration::from_millis(50));
            assert_eq!(
                told.lock().unwrap().last(),
                Some(&true),
                "a hung unit is told busy: {:?}",
                told.lock().unwrap()
            );
            drop(held);
            inbox.stop();
        });
        let told = told.lock().unwrap();
        for (i, busy) in told.iter().enumerate() {
            if !busy {
                assert!(told[i - 1], "idle comes after a unit: {told:?}");
            }
        }
    }

    #[test]
    fn a_bell_rung_counts_as_work_waiting_only_while_the_task_runs() {
        let inbox = TaskInbox::new();
        inbox.ring();
        assert!(
            !inbox.unanswered(),
            "a task that never started leaves the bell rung: not a stuck thread"
        );
        inbox.set_alive(true);
        assert!(inbox.unanswered(), "a parked thread leaves the bell rung");
        inbox.set_alive(false);
        assert!(!inbox.unanswered(), "a task that ended answers nothing");
    }

    #[test]
    fn a_write_to_a_task_that_never_started_is_503_at_once() {
        // The edge case of the spec: the thread could not start, the writes do not wait.
        let inbox = TaskInbox::new();
        let begun = std::time::Instant::now();
        let response = inbox.submit_write(
            RecipeWriteTicket::set_enabled("x".into(), true),
            Duration::from_secs(5),
        );
        assert_eq!(response.status, 503);
        assert_eq!(
            response.body.as_deref(),
            Some(r#"{"error":"Recipes busy"}"#)
        );
        assert!(begun.elapsed() < Duration::from_secs(1), "answered at once");
        assert!(!inbox.pending(), "nothing was left waiting");
    }

    #[test]
    fn a_burst_of_calls_yields_after_the_third_call_that_passes_300_ms() {
        let (mut home, mut task, _log, _) = world(|log, clock| {
            let mut probe = Probe::new("probe", log, clock);
            probe.call_ms = 120;
            probe
        });
        home.engine().accept_events(vec![
            zone_event(true),
            zone_event(false),
            zone_event(true),
            zone_event(false),
        ]);
        let access = Exclusive::new(&mut home);
        assert_eq!(task.step(&access), Step::Worked, "120 ms");
        assert_eq!(task.step(&access), Step::Worked, "240 ms");
        assert_eq!(
            task.step(&access),
            Step::Yield,
            "360 ms, after the call finished"
        );
        assert_eq!(task.step(&access), Step::Worked, "the burst starts again");
    }

    #[test]
    fn with_no_work_the_task_is_idle_until_the_next_timer_or_at_most_a_second() {
        let (mut home, mut task, _log, _) = world(|log, clock| {
            let mut probe = Probe::new("probe", log, clock);
            probe.deadline = Deadline::At {
                mono: Some(1_400),
                wall: None,
            };
            probe
        });
        let access = Exclusive::new(&mut home);
        assert_eq!(task.step(&access), Step::Idle { until: 1_400 });
        let (mut home, mut task, _log, _) = world(|log, clock| Probe::new("probe", log, clock));
        let access = Exclusive::new(&mut home);
        assert_eq!(task.step(&access), Step::Idle { until: 2_000 });
    }

    #[test]
    fn an_apply_that_finds_the_instance_restarted_drops_its_intentions() {
        let (mut home, mut task, log, _) = world(|log, clock| Probe::new("probe", log, clock));
        let id = home.recipes().instances().next().unwrap().id;
        let plan = home.engine().plan_call(id).unwrap();
        // The instance is restarted between the plan and the apply: another handle.
        let access = Exclusive::new(&mut home);
        task.update(&access, &id.to_string(), json!({"a": 1}))
            .unwrap();
        let before = home.recipes().interest().zones_len();
        home.engine().apply_call(
            &plan,
            Ok(Some(Update {
                state: Some(r#"{"x":1}"#.into()),
                listen: Some(vec![ListenEntry::Zone {
                    zone: "00000000-0000-4000-8000-0000000000aa".into(),
                }]),
            })),
            vec![(solite_recipe_sdk::Level::Info, "from the old call".into())],
            1_000,
            1_000,
        );
        // The line stays, the listen set does not change.
        assert_eq!(home.recipes().interest().zones_len(), before);
        assert!(
            home.recipes()
                .log(&id.to_string(), 5)
                .iter()
                .any(|e| &*e.message == "from the old call")
        );
        assert!(lines(&log).iter().any(|l| l == "start"));
    }

    #[test]
    fn a_129th_waiting_delivery_drops_the_oldest_and_counts_it() {
        let (mut home, _task, _log, _) = world(|log, clock| Probe::new("probe", log, clock));
        home.engine().accept_events(
            (0..=MAX_CARRIED_EVENTS)
                .map(|n| zone_event(n % 2 == 0))
                .collect(),
        );
        let figures = home.recipe_queue();
        assert_eq!(figures.waiting as usize, MAX_CARRIED_EVENTS);
        assert_eq!(figures.dropped, 1);
    }

    #[test]
    fn past_the_bound_a_settle_becomes_the_generic_check_and_a_repeated_one_is_queued_once() {
        let (mut home, _task, _log, _) = world(|log, clock| Probe::new("probe", log, clock));
        let change = |n: u8| Settle {
            equipment: Some((
                crate::devices::Id::from_random([n; 16]),
                format!("Light {n}"),
            )),
            zone: None,
        };
        for _ in 0..3 {
            home.settle_recipes(change(1), 0);
        }
        assert_eq!(home.recipes().settles_waiting(), 1, "queued once");
        for n in 2..=u8::try_from(MAX_PENDING_SETTLES).unwrap() {
            home.settle_recipes(change(n), 0);
        }
        assert_eq!(home.recipes().settles_waiting(), MAX_PENDING_SETTLES);
        assert_eq!(home.recipe_queue().settles_merged, 0);
        home.settle_recipes(change(100), 0);
        assert_eq!(home.recipe_queue().settles_merged, 1);
        // The 8 are settled one after the other, then the generic check, which is the last.
        let mut ran = Vec::new();
        while let Some(settle) = home.engine().next_settle() {
            ran.push(settle);
        }
        assert_eq!(ran.len(), MAX_PENDING_SETTLES + 1);
        assert_eq!(ran.last(), Some(&Settle::default()));
        assert!(
            ran[..MAX_PENDING_SETTLES]
                .iter()
                .all(|s| s.equipment.is_some())
        );
    }

    #[test]
    fn a_write_waiting_during_a_settle_goes_after_the_sub_unit_in_progress_and_before_the_next() {
        let (mut home, mut task, log, _) = world(|log, clock| Probe::new("probe", log, clock));
        // Three more instances: the settle touches four.
        for n in 1..4u8 {
            let id = crate::devices::Id::from_random([n; 16]);
            task.create(&Exclusive::new(&mut home), "probe", json!({}), id)
                .unwrap();
        }
        log.lock().unwrap().clear();
        let first = home.recipes().instances().next().unwrap().id;
        home.settle_recipes(Settle::default(), 0);
        let access = Exclusive::new(&mut home);
        assert_eq!(task.step(&access), Step::Worked);
        assert_eq!(lines(&log), ["prune"], "one sub-unit of the settle");
        // A write arrives: it is taken before the settle's next sub-unit.
        home.engine().request_direct(InternalWrite {
            id: first,
            enabled: None,
            params: serde_json::from_str(r#"{"mark":"write"}"#).ok(),
        });
        let access = Exclusive::new(&mut home);
        assert_eq!(task.step(&access), Step::Worked);
        let seen = lines(&log);
        assert!(
            seen[1].starts_with("validate {\"mark\":\"write\"}"),
            "{seen:?}"
        );
        assert!(!seen[1..].iter().any(|l| l == "prune"), "{seen:?}");
        task.step_all(&access);
        assert_eq!(lines(&log).iter().filter(|l| *l == "prune").count(), 4);
    }

    #[test]
    fn the_inline_driver_returns_after_64_units() {
        let (mut home, task, _log, _) = world(|log, clock| Probe::new("probe", log, clock));
        home.engine()
            .accept_events((0..100).map(|n| zone_event(n % 2 == 0)).collect());
        let cell = Mutex::new(home);
        let mut inline = InlineRecipes(task);
        inline.after_turn(&cell);
        assert_eq!(crate::devices::lock(&cell).recipe_queue().waiting, 36);
    }

    #[test]
    fn a_host_read_sees_the_home_as_it_is_at_that_read_and_the_zone_of_the_calls_start() {
        use crate::api::{Reach, Request, handle};
        use crate::recipes::locked_host::{CallContext, LockedHost};
        use crate::recipes::native::RecipeName;

        let mut counter = 0u8;
        let mut random = move |buffer: &mut [u8]| -> Result<(), String> {
            counter = counter.wrapping_add(1);
            buffer.fill(counter);
            Ok(())
        };
        let mut home = Home::new(1_795_252_323_120);
        let request =
            |method: &'static str, path: &str, body: &'static str| (method, path.to_string(), body);
        let answer =
            |home: &mut Home,
             r: (&'static str, String, &'static str),
             random: &mut dyn FnMut(&mut [u8]) -> Result<(), String>| {
                handle(
                    home,
                    &Request {
                        method: r.0,
                        path: &r.1,
                        host: Some("127.0.0.1:8080"),
                        port: 8080,
                        reach: Reach::Loopback,
                        content_type: Some("application/json"),
                        authorization: None,
                        content_length: None,
                        body: r.2.as_bytes(),
                    },
                    1_795_252_323_120,
                    random,
                )
            };
        let made = answer(
            &mut home,
            request("POST", "/api/v1/zones", r#"{"name":"Attic"}"#),
            &mut random,
        );
        let zone = serde_json::from_str::<serde_json::Value>(&made.body.unwrap()).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let home = Arc::new(Mutex::new(home));
        let names = RecipeName {
            id: Arc::from("x"),
            name: Arc::from("x"),
        };
        let ctx = CallContext {
            mono: 0,
            wall: 1_795_252_323_120,
            zone: crate::settings::tz::TimeZone::UTC,
            sun: crate::settings::sun::Sunlight::default(),
        };
        let host = LockedHost::new(
            &*home,
            crate::devices::Id::from_random([1; 16]),
            &names,
            &ctx,
            None,
        );
        let first = host.zone_data(&zone);
        // Between two reads of one call the zone is deleted, and the zone's rules change.
        {
            let mut guard = crate::devices::lock(&home);
            let gone = answer(
                &mut guard,
                request("DELETE", &format!("/api/v1/zones/{zone}"), ""),
                &mut random,
            );
            assert_eq!(gone.status, 204);
            guard.engine();
        }
        let second = host.zone_data(&zone);
        assert!(
            first.is_some() && second.is_none(),
            "the first read saw the old home"
        );
        // The time zone of the call is the one it started with.
        assert_eq!(host.utc_offset_seconds(1_795_252_323_120), 0);
    }
}
