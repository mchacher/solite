//! The engine's half of each unit of the recipes task (spec 099, R3): what to call (`plan_*`, run
//! under the home lock: they copy what the call needs) and what to keep of the answer (`apply_*`,
//! run under the lock again). The call itself is the task's (`task.rs`), with no lock held. Nothing
//! here calls a recipe: whatever the recipe must be told (to forget an instance, to drop its
//! runtime) is left as a `RunnerCmd` for the task to run.

use std::collections::VecDeque;

use serde_json::Value;
use solite_recipe_sdk::{
    Change, ChangedEquipment, ErrorKind, Event as SdkEvent, Level, Pruned, RecipeError,
    StateSource, Update,
};

use super::native::RecipeName;
use super::{
    Carried, Failed, MAX_CARRIED_EVENTS, MAX_INSTANCES, MAX_INSTANCES_PER_SCRIPT, MAX_PARAMS_BYTES,
    MAX_PENDING_SETTLES, NO_STATE, Pending, Provider, RecipeEngine, RecipeInstance, RunnerCmd,
    Running, SCRIPT_MAX_AUTO_RESTARTS, SCRIPT_RESTART_DELAY_MS, SCRIPT_RESTART_WINDOW_MS, Settle,
    Slot, announce, check_depth, forget_state, keep_running, not_found, params_text, provider_of,
    prune_equipment, sdk_event, stop_running, watched,
};
use crate::devices::Id;
use crate::failure::{Failure, Outcome};
use crate::home::events::{Event, cut};
use crate::live::EngineEvent;

/// The equipment's name in a waiting settle is cut at this many bytes (on a character boundary): a
/// pending change stays small, and the line of the log shows at most that much of the name.
const MAX_SETTLE_NAME_BYTES: usize = 64;

/// Mode runs waiting for the task, at most: 8 activations (one a mode, `MAX_MODES`: a new one of a
/// mode replaces its waiting run, so an activation is never refused) and 8 pairs of a mode and a
/// zone applied by hand (a ninth is refused: `apply-to-zone` answers 503 `Recipes busy`).
pub(crate) const MAX_PENDING_WRITES: usize = 16;
const MAX_PENDING_PAIRS: usize = 8;

/// A mode's recipe actions waiting for the task (spec 061, spec 099): the actions are not copied,
/// the task reads the mode's impacts again when it runs them (the file is the only copy), so
/// nothing a mode holds is lost to a queue's bound and the queue holds ids only. `zone` is the
/// pair applied by hand, `None` for an activation (every impact of the mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModeRun {
    pub mode: Id,
    pub zone: Option<Id>,
}

/// What waits for the task: a mode's run (the unit tests of the task also put a write of their
/// own, to see the order the task takes things in).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PendingRun {
    Mode(ModeRun),
    #[cfg(test)]
    Direct(InternalWrite),
}

/// What a mode asks of one instance, the actions of one run merged: the last toggle wins and the
/// params the actions gave, merged in order. The task runs it as it runs an API write, and nobody
/// waits for the answer. Made when the task runs the mode, never queued.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InternalWrite {
    pub id: Id,
    pub enabled: Option<bool>,
    pub params: Option<serde_json::Map<String, Value>>,
}

/// What one call into a running instance needs: which instance, which recipe and handle, and the
/// names its orders carry.
#[derive(Debug, Clone)]
pub(crate) struct CallPlan {
    pub id: Id,
    pub provider: usize,
    pub handle: u32,
    pub names: RecipeName,
}

/// One delivery: an event for one instance.
pub(crate) struct Delivery {
    pub call: CallPlan,
    pub event: SdkEvent,
}

/// What a start needs.
pub(crate) struct StartCall {
    pub call: CallPlan,
    pub params: Value,
    pub restored: Option<Box<str>>,
}

/// How a start is to go on.
pub(crate) enum StartPlan {
    /// The instance is gone: nothing to do.
    Gone,
    /// The start is refused without a call: the error is the instance's (or the recipe's).
    Refused(RecipeError),
    Call(StartCall),
}

/// What a validation needs.
pub(crate) struct ValidateCall {
    pub provider: usize,
    pub names: RecipeName,
}

pub(crate) enum ValidatePlan {
    Refused(RecipeError),
    Call(ValidateCall),
}

/// What a prune needs.
pub(crate) struct PruneCall {
    pub call: CallPlan,
    pub params: Value,
    pub what: Change,
}

/// What a refresh needs.
pub(crate) struct RefreshCall {
    pub call: CallPlan,
    pub params: Value,
}

/// What the settle's check of one instance leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Checked {
    /// The recipe failed as a whole (its own bookkeeping done).
    Nothing,
    /// The instance was disabled: something is to be written.
    Disabled,
    /// The instance was stopped to start again with its settings.
    Restart,
    /// The instance is kept: it takes again what it resolved from the home.
    Refresh,
}

impl RecipeEngine {
    // ---- The slots, by id ----

    fn slot_index(&self, id: Id) -> Option<usize> {
        self.slots.iter().position(|s| s.instance.id == id)
    }

    /// The call plan of the running instance `id`, `None` when it does not run.
    pub(crate) fn plan_call(&self, id: Id) -> Option<CallPlan> {
        let slot = &self.slots[self.slot_index(id)?];
        let running = slot.running.as_ref()?;
        Some(CallPlan {
            id,
            provider: running.provider,
            handle: running.handle,
            names: self.natives.get(running.provider)?.names.clone(),
        })
    }

    /// The plans of every running instance, in creation order.
    pub(crate) fn running_plans(&self) -> Vec<CallPlan> {
        self.slots
            .iter()
            .filter_map(|slot| self.plan_call(slot.instance.id))
            .collect()
    }

    /// True when the instance still runs with this handle on this recipe (what a plan saw).
    fn still(&self, call: &CallPlan) -> bool {
        self.slot_index(call.id)
            .and_then(|i| self.slots[i].running.as_ref())
            .is_some_and(|running| {
                running.handle == call.handle
                    && running.provider == call.provider
                    && self
                        .natives
                        .get(call.provider)
                        .is_some_and(|n| std::sync::Arc::ptr_eq(&n.names.id, &call.names.id))
            })
    }

    /// True when an instance runs (the task has something to deliver to).
    pub(crate) fn any_running(&self) -> bool {
        self.slots.iter().any(|s| s.running.is_some())
    }

    // ---- Starting ----

    /// What starting the instance `id` (stopped) needs. A script recipe runs at most
    /// `MAX_INSTANCES_PER_SCRIPT` instances, whether they were created, restored, restarted after
    /// a failure or updated.
    pub(crate) fn plan_start(&self, id: Id) -> StartPlan {
        let Some(index) = self.slot_index(id) else {
            return StartPlan::Gone;
        };
        let slot = &self.slots[index];
        let handle = self.next_handle;
        let provider = provider_of(&self.natives, &slot.instance.recipe_id)
            .map(|Provider::Native(provider)| provider);
        let full = provider.is_some_and(|p| {
            self.natives[p].is_script()
                && self
                    .slots
                    .iter()
                    .filter(|s| s.running.as_ref().is_some_and(|r| r.provider == p))
                    .count()
                    >= MAX_INSTANCES_PER_SCRIPT
        });
        match provider {
            None => StartPlan::Refused(RecipeError::instance(format!(
                "Recipe not found: {}",
                slot.instance.recipe_id
            ))),
            Some(_) if full => StartPlan::Refused(RecipeError::instance(format!(
                "Too many instances of {} (max {MAX_INSTANCES_PER_SCRIPT})",
                slot.instance.recipe_id
            ))),
            Some(provider) => {
                let native = &self.natives[provider];
                if let Some(reason) = native.failure() {
                    return StartPlan::Refused(RecipeError::recipe(reason.to_string()));
                }
                // The parsed value lives for this start only.
                match serde_json::from_str::<Value>(&slot.instance.params) {
                    Err(e) => StartPlan::Refused(RecipeError::instance(format!(
                        "params are not JSON: {e}"
                    ))),
                    Ok(params) => StartPlan::Call(StartCall {
                        call: CallPlan {
                            id,
                            provider,
                            handle,
                            names: native.names.clone(),
                        },
                        params,
                        restored: slot.restored.clone(),
                    }),
                }
            }
        }
    }

    /// Keeps what a start gave, or logs why it did not. A failure is the instance's log line
    /// `<failed>: <error>`, and the instance stays stopped; with `tell_error` it is also a
    /// `recipe.instance.error` event (only the start right after a create does, as Sowel's
    /// `createInstance`). A failure of the recipe as a whole (a script that overran its bounds)
    /// stops every instance of it (`fail_script`) and is the error's kind.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_start(
        &mut self,
        id: Id,
        call: Option<&CallPlan>,
        result: Result<(Update, Option<StateSource>), RecipeError>,
        lines: Vec<(Level, String)>,
        wall: u64,
        mono: u64,
        failed: &str,
        tell_error: bool,
    ) -> Result<(), RecipeError> {
        let Some(index) = self.slot_index(id) else {
            // The instance went while the recipe started it: the recipe forgets it.
            if let (Some(call), Ok(_)) = (call, &result) {
                self.cmds.push(RunnerCmd::Stop {
                    provider: call.provider,
                    handle: call.handle,
                });
            }
            return Ok(());
        };
        let provider = call.map(|c| c.provider);
        let slot = &mut self.slots[index];
        RecipeEngine::push_lines(slot, &mut self.next_log_id, wall, lines);
        match (result, call) {
            (Ok((update, source)), Some(call)) => {
                if call.handle != self.next_handle || slot.running.is_some() {
                    // A start slipped in between: this one is dropped (cannot happen while the
                    // task is the only one that starts instances).
                    log::debug!("recipes: start of {id} found the instance changed, dropped");
                    self.cmds.push(RunnerCmd::Stop {
                        provider: call.provider,
                        handle: call.handle,
                    });
                    return Ok(());
                }
                let slot = &mut self.slots[index];
                self.interest_stale = true;
                self.next_handle = self.next_handle.wrapping_add(1);
                slot.restored = None;
                slot.unsaved = true;
                let started = update.state.as_deref().is_some_and(|s| s != NO_STATE);
                if let Some(state) = update.state.as_deref() {
                    let mark = watched(state);
                    if mark != slot.watched {
                        slot.watched = mark;
                        slot.urgent = true;
                    }
                }
                if update.listen.is_none() {
                    // The SDK's contract: a start gives its listen set. Without one the instance
                    // listens to nothing; said, not hidden.
                    log::warn!(
                        "recipes: {} started with no listen set: it hears no event",
                        slot.instance.recipe_id
                    );
                }
                slot.running = Some(Running {
                    provider: call.provider,
                    handle: call.handle,
                    listen: update
                        .listen
                        .as_deref()
                        .map(|l| self.listens.indexes(l))
                        .unwrap_or_default(),
                    source,
                });
                let (id, recipe) = (slot.instance.id, &slot.instance.recipe_id);
                announce(&self.live, || EngineEvent::RecipeInstanceStarted {
                    instance_id: id,
                    recipe_id: recipe.clone(),
                });
                // A start that wrote state keys is a write of them.
                if started {
                    announce(&self.live, || EngineEvent::RecipeInstanceStateChanged {
                        instance_id: id,
                        recipe_id: recipe.clone(),
                    });
                }
                Ok(())
            }
            (Ok(_), None) => Ok(()),
            (Err(error), _) => {
                let slot = &mut self.slots[index];
                slot.running = None;
                let (id, recipe) = (slot.instance.id, slot.instance.recipe_id.clone());
                if error.kind == ErrorKind::Recipe {
                    let message = format!("Script recipe failed: {}", error.message);
                    RecipeEngine::push_log(
                        slot,
                        &mut self.next_log_id,
                        wall,
                        Level::Error,
                        &message,
                    );
                    announce(&self.live, || EngineEvent::RecipeInstanceError {
                        instance_id: id,
                        recipe_id: recipe.clone(),
                        error: message.clone(),
                    });
                    if let Some(provider) = provider.or_else(|| {
                        provider_of(&self.natives, &recipe).map(|Provider::Native(p)| p)
                    }) {
                        self.fail_script(provider, error.message.clone(), wall, mono);
                    }
                    return Err(error);
                }
                let message = format!("{failed}: {}", error.message);
                RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Error, &message);
                if tell_error {
                    announce(&self.live, || EngineEvent::RecipeInstanceError {
                        instance_id: id,
                        recipe_id: recipe.clone(),
                        error: error.message.clone(),
                    });
                }
                Err(error)
            }
        }
    }

    /// The instances `start_all` is to start, in order: the ones that are enabled and not running,
    /// the others logged and left (an unknown recipe, oversized parameters, a script recipe's
    /// fifth instance).
    pub(crate) fn plan_start_all(&mut self, wall: u64) -> Vec<Id> {
        let mut ids = Vec::new();
        for index in 0..self.slots.len() {
            let provider = self
                .provider(&self.slots[index].instance.recipe_id)
                .map(|Provider::Native(i)| i);
            let slot = &mut self.slots[index];
            if !slot.instance.enabled || slot.running.is_some() {
                continue;
            }
            if provider.is_none() {
                let message = format!(
                    "Failed to restore: Recipe not found: {}",
                    slot.instance.recipe_id
                );
                RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Error, &message);
                continue;
            }
            if slot.instance.params.len() > MAX_PARAMS_BYTES {
                RecipeEngine::push_log(
                    slot,
                    &mut self.next_log_id,
                    wall,
                    Level::Error,
                    "Failed to restore: params too large",
                );
                continue;
            }
            if let Some(provider) = provider
                && self.natives[provider].is_script()
            {
                let recipe_id = &self.slots[index].instance.recipe_id;
                let before = self.slots[..index]
                    .iter()
                    .filter(|s| &s.instance.recipe_id == recipe_id)
                    .count();
                if before >= MAX_INSTANCES_PER_SCRIPT {
                    let message = format!(
                        "Failed to restore: Too many instances of {recipe_id} (max {MAX_INSTANCES_PER_SCRIPT})"
                    );
                    let slot = &mut self.slots[index];
                    RecipeEngine::push_log(
                        slot,
                        &mut self.next_log_id,
                        wall,
                        Level::Error,
                        &message,
                    );
                    continue;
                }
            }
            ids.push(self.slots[index].instance.id);
        }
        ids
    }

    /// The enabled instances of a recipe that are not running, in creation order (the ones kept
    /// while it was absent, or stopped for an update).
    pub(crate) fn startable_of(&self, recipe_id: &str) -> Vec<Id> {
        self.slots
            .iter()
            .filter(|s| {
                s.instance.recipe_id == recipe_id && s.instance.enabled && s.running.is_none()
            })
            .map(|s| s.instance.id)
            .collect()
    }

    /// What starting the instances of a recipe leaves to say: the interest is read again.
    pub(crate) fn started_some(&mut self) {
        self.interest_stale = true;
        self.compact_listens();
    }

    // ---- Validating ----

    /// What validating params for a recipe needs.
    pub(crate) fn plan_validate(&self, recipe_id: &str) -> ValidatePlan {
        match self.provider(recipe_id) {
            Some(Provider::Native(index)) => {
                let native = &self.natives[index];
                if let Some(reason) = native.failure() {
                    return ValidatePlan::Refused(RecipeError::recipe(reason.to_string()));
                }
                ValidatePlan::Call(ValidateCall {
                    provider: index,
                    names: native.names.clone(),
                })
            }
            None => ValidatePlan::Refused(RecipeError::instance(format!(
                "Recipe not found: {recipe_id}"
            ))),
        }
    }

    /// The failure a validation that went wrong is: 400 for the params, and 500 (with the recipe
    /// failed) when the script as a whole failed while checking them.
    pub(crate) fn validation_failure(
        &mut self,
        recipe_id: &str,
        error: RecipeError,
        wall: u64,
        mono: u64,
    ) -> Failure {
        if error.kind == ErrorKind::Recipe {
            if let Some(Provider::Native(provider)) = self.provider(recipe_id) {
                self.fail_script(provider, error.message.clone(), wall, mono);
            }
            return Failure::new(500, format!("Script recipe failed: {}", error.message));
        }
        Failure::new(400, format!("Invalid params: {}", error.message))
    }

    // ---- Script recipes: failure and return (spec 041, R3.5, R3.6) ----

    /// A script recipe failed as a whole: its runtime is dropped (the task does it), each running
    /// instance of it stops with `Script recipe failed: <reason>` and the events
    /// `recipe.instance.stopped` and `recipe.instance.error`. The instances stay enabled and
    /// nothing is written. The engine and the other recipes run on.
    pub(crate) fn fail_script(&mut self, provider: usize, reason: String, wall: u64, mono: u64) {
        self.interest_stale = true;
        let Some(native) = self.natives.get_mut(provider) else {
            return;
        };
        let Some(meta) = native.script.as_mut() else {
            return;
        };
        if meta.failed.is_some() {
            return;
        }
        // The runtime goes with the recipe.
        self.cmds.push(RunnerCmd::Drop { provider });
        meta.restarts
            .retain(|at| mono.saturating_sub(*at) < SCRIPT_RESTART_WINDOW_MS);
        meta.failed = Some(Failed {
            since: mono,
            reason: reason.clone(),
        });
        log::error!("script recipe {} failed: {reason}", native.names.id);
        let message = format!("Script recipe failed: {reason}");
        for slot in &mut self.slots {
            if slot.running.as_ref().map(|r| r.provider) != Some(provider) {
                continue;
            }
            // The recipe is gone: there is nothing to tell it.
            if let Some(running) = slot.running.take() {
                keep_running(slot, &running);
            }
            RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Error, &message);
            RecipeEngine::announce_stopped(&self.live, slot);
            let (id, recipe) = (slot.instance.id, &slot.instance.recipe_id);
            announce(&self.live, || EngineEvent::RecipeInstanceError {
                instance_id: id,
                recipe_id: recipe.clone(),
                error: message.clone(),
            });
        }
        self.forget_when_no_restart_is_left(provider, mono);
        self.compact_listens();
    }

    /// A failed script with no restart by itself left: only a person, or a day, brings it back.
    pub(crate) fn forget_when_no_restart_is_left(&mut self, provider: usize, mono: u64) {
        let Some(native) = self.natives.get(provider) else {
            return;
        };
        let recent = |meta: &super::ScriptMeta| {
            let ages = meta.restarts.iter().map(|at| mono.saturating_sub(*at));
            ages.filter(|age| *age < SCRIPT_RESTART_WINDOW_MS).count()
        };
        if native.script.as_ref().map_or(0, recent) >= SCRIPT_MAX_AUTO_RESTARTS {
            let id = native.names.id.to_string();
            self.forget_states_of(&id);
        }
    }

    /// The instances of a recipe start from nothing the next time, as after a disable.
    pub(crate) fn forget_states_of(&mut self, id: &str) {
        let slots = self.slots.iter_mut();
        slots
            .filter(|slot| slot.instance.recipe_id == id)
            .for_each(forget_state);
    }

    /// A script that failed and may come back by itself: a minute after the failure, at most
    /// `SCRIPT_MAX_AUTO_RESTARTS` times in 24 hours. The first one due.
    pub(crate) fn due_restart(&self, mono: u64) -> Option<usize> {
        (0..self.natives.len()).find(|provider| {
            self.natives[*provider].script.as_ref().is_some_and(|meta| {
                meta.failed.as_ref().is_some_and(|failed| {
                    let recent = meta
                        .restarts
                        .iter()
                        .filter(|at| mono.saturating_sub(**at) < SCRIPT_RESTART_WINDOW_MS)
                        .count();
                    recent < SCRIPT_MAX_AUTO_RESTARTS
                        && mono.saturating_sub(failed.since) >= SCRIPT_RESTART_DELAY_MS
                })
            })
        })
    }

    /// The earliest monotonic time a failed script is due to come back, when one waits.
    pub(crate) fn next_restart_at(&self) -> Option<u64> {
        self.natives
            .iter()
            .filter_map(|native| native.script.as_ref())
            .filter_map(|meta| {
                let failed = meta.failed.as_ref()?;
                (meta.restarts.len() < SCRIPT_MAX_AUTO_RESTARTS)
                    .then(|| failed.since.saturating_add(SCRIPT_RESTART_DELAY_MS))
            })
            .min()
    }

    /// True when the script recipe at `provider` failed and is waiting to come back.
    pub(crate) fn is_failed(&self, provider: usize) -> bool {
        self.natives
            .get(provider)
            .is_some_and(|native| native.failure().is_some())
    }

    /// The reason a failed script failed.
    pub(crate) fn failure_of(&self, provider: usize) -> Option<String> {
        self.natives
            .get(provider)
            .and_then(|native| native.failure().map(str::to_string))
    }

    /// A failed script recipe is about to be made again: the restart is counted (the 3 of 24
    /// hours, when `auto`). False when it is not failed (nothing to do).
    pub(crate) fn plan_restart(&mut self, provider: usize, mono: u64, auto: bool) -> bool {
        let Some(meta) = self
            .natives
            .get_mut(provider)
            .and_then(|native| native.script.as_mut())
        else {
            return false;
        };
        if meta.failed.is_none() {
            return false;
        }
        meta.restarts
            .retain(|at| mono.saturating_sub(*at) < SCRIPT_RESTART_WINDOW_MS);
        if auto {
            meta.restarts.push(mono);
        }
        true
    }

    /// The runners made the recipe again (`rebuilt` Ok) or could not (the reason): the enabled
    /// instances are told, and wait to be started, one unit each.
    pub(crate) fn apply_restart(
        &mut self,
        provider: usize,
        rebuilt: Result<(), String>,
        wall: u64,
        mono: u64,
        auto: bool,
    ) -> Result<(), String> {
        let Some(native) = self.natives.get_mut(provider) else {
            return Ok(());
        };
        let Some(meta) = native.script.as_mut() else {
            return Ok(());
        };
        let restarts = meta.restarts.len();
        if let Err(reason) = rebuilt {
            meta.failed = Some(Failed {
                since: mono,
                reason: reason.clone(),
            });
            let message = format!("Script recipe failed: {reason}");
            for slot in &mut self.slots {
                if slot.instance.enabled && slot.instance.recipe_id == *native.names.id {
                    RecipeEngine::push_log(
                        slot,
                        &mut self.next_log_id,
                        wall,
                        Level::Error,
                        &message,
                    );
                }
            }
            self.forget_when_no_restart_is_left(provider, mono);
            return Err(reason);
        }
        meta.failed = None;
        let message = if auto {
            format!("Script recipe restarted ({restarts} of {SCRIPT_MAX_AUTO_RESTARTS} in 24 h)")
        } else {
            "Script recipe restarted".to_string()
        };
        // The enabled instances, in order: the log says so now, the starts follow.
        let mut waiting = Vec::new();
        for slot in &mut self.slots {
            let mine = provider_of(&self.natives, &slot.instance.recipe_id)
                == Some(Provider::Native(provider));
            if !mine || !slot.instance.enabled || slot.running.is_some() {
                continue;
            }
            RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Info, &message);
            waiting.push(slot.instance.id);
        }
        if let Some(meta) = self.natives[provider].script.as_mut() {
            meta.to_start = waiting;
        }
        self.interest_stale = true;
        self.compact_listens();
        Ok(())
    }

    /// The next instance a restart left waiting to start (of the first recipe that has one), in
    /// order; the ones deleted, disabled or running meanwhile are skipped.
    pub(crate) fn next_to_start(&mut self) -> Option<Id> {
        for provider in 0..self.natives.len() {
            loop {
                let native = &mut self.natives[provider];
                if native.script.is_none() {
                    break;
                }
                if native.failure().is_some() {
                    if let Some(meta) = native.script.as_mut() {
                        meta.to_start.clear();
                    }
                    break;
                }
                let Some(meta) = native.script.as_mut() else {
                    break;
                };
                if meta.to_start.is_empty() {
                    break;
                }
                let id = meta.to_start.remove(0);
                let Some(index) = self.slots.iter().position(|s| s.instance.id == id) else {
                    continue;
                };
                if !self.slots[index].instance.enabled || self.slots[index].running.is_some() {
                    continue;
                }
                self.interest_stale = true;
                return Some(id);
            }
        }
        None
    }

    // ---- Changes ----

    /// The provider of a recipe an instance is made for: 404 `Recipe not found: <id>`.
    pub(crate) fn create_provider(&self, recipe_id: &str) -> Outcome<usize> {
        match self.provider(recipe_id) {
            Some(Provider::Native(provider)) => Ok(provider),
            None => Err(Failure::new(404, format!("Recipe not found: {recipe_id}"))),
        }
    }

    /// The checks of a create that need no call: 400 for too many instances, params too large or
    /// too deeply nested. The params as text.
    pub(crate) fn create_checks(
        &self,
        provider: usize,
        recipe_id: &str,
        params: &Value,
    ) -> Outcome<Box<str>> {
        if self.natives[provider].is_script()
            && self
                .slots
                .iter()
                .filter(|s| s.instance.recipe_id == recipe_id)
                .count()
                >= MAX_INSTANCES_PER_SCRIPT
        {
            return Err(Failure::new(
                400,
                format!("Too many instances of {recipe_id} (max {MAX_INSTANCES_PER_SCRIPT})"),
            ));
        }
        if self.slots.len() >= MAX_INSTANCES {
            return Err(Failure::new(
                400,
                format!("Too many recipe instances (max {MAX_INSTANCES})"),
            ));
        }
        let text = params_text(params)
            .ok_or_else(|| Failure::new(400, "Invalid params: params too large"))?;
        check_depth(params)?;
        Ok(text)
    }

    /// The instance is valid: it exists (enabled), its creation is in its log and told.
    pub(crate) fn commit_create(
        &mut self,
        recipe_id: &str,
        id: Id,
        text: Box<str>,
        wall: u64,
    ) -> RecipeInstance {
        let instance = RecipeInstance {
            id,
            recipe_id: recipe_id.to_string(),
            params: text,
            enabled: true,
            created_at: wall,
        };
        let mut slot = Slot {
            instance: instance.clone(),
            running: None,
            log: VecDeque::new(),
            restored: None,
            watched: 0,
            urgent: false,
            waits_clock: false,
            unsaved: true,
        };
        RecipeEngine::push_log(
            &mut slot,
            &mut self.next_log_id,
            wall,
            Level::Info,
            "Instance created",
        );
        self.slots.push(slot);
        announce(&self.live, || EngineEvent::RecipeInstanceCreated {
            instance_id: id,
            recipe_id: recipe_id.to_string(),
        });
        instance
    }

    /// A script recipe that failed at once when its new instance started: the instance is not
    /// kept.
    pub(crate) fn rollback_create(&mut self, id: Id) {
        let Some(index) = self.slot_index(id) else {
            return;
        };
        let slot = self.slots.remove(index);
        announce(&self.live, || EngineEvent::RecipeInstanceRemoved {
            instance_id: id,
            recipe_id: slot.instance.recipe_id.clone(),
        });
        self.compact_listens();
    }

    /// What an update starts from: the instance and its recipe (404).
    pub(crate) fn update_target(&self, id: &str) -> Outcome<(Id, String, usize)> {
        let index = self.index_of(id).ok_or_else(not_found)?;
        let recipe_id = self.slots[index].instance.recipe_id.clone();
        let Some(Provider::Native(provider)) = self.provider(&recipe_id) else {
            return Err(Failure::new(404, format!("Recipe not found: {recipe_id}")));
        };
        Ok((self.slots[index].instance.id, recipe_id, provider))
    }

    /// The new params are valid: the instance stops (the recipe forgets it), keeps them, and is
    /// to start again if it is enabled. The instance and whether it is enabled.
    pub(crate) fn commit_update(
        &mut self,
        id: Id,
        text: Box<str>,
    ) -> Outcome<(RecipeInstance, bool)> {
        let index = self.slot_index(id).ok_or_else(not_found)?;
        let slot = &mut self.slots[index];
        if stop_running(&mut self.cmds, slot) {
            self.interest_stale = true;
            RecipeEngine::announce_stopped(&self.live, slot);
        }
        slot.instance.params = text;
        Ok((slot.instance.clone(), slot.instance.enabled))
    }

    /// Stops an instance, forgets it and its log.
    pub fn delete(&mut self, id: &str) -> Outcome<()> {
        let index = self.index_of(id).ok_or_else(not_found)?;
        let mut slot = self.slots.remove(index);
        self.removed_unsaved = true;
        if stop_running(&mut self.cmds, &mut slot) {
            self.interest_stale = true;
            RecipeEngine::announce_stopped(&self.live, &slot);
        }
        let (id, recipe) = (slot.instance.id, &slot.instance.recipe_id);
        announce(&self.live, || EngineEvent::RecipeInstanceRemoved {
            instance_id: id,
            recipe_id: recipe.clone(),
        });
        self.compact_listens();
        Ok(())
    }

    /// Deletes every instance of a recipe, as `delete` does one by one (events, logs forgotten).
    /// The number deleted.
    pub fn delete_instances_of(&mut self, recipe_id: &str) -> usize {
        let ids: Vec<String> = self
            .slots
            .iter()
            .filter(|slot| slot.instance.recipe_id == recipe_id)
            .map(|slot| slot.instance.id.to_string())
            .collect();
        ids.iter().filter(|id| self.delete(id).is_ok()).count()
    }

    /// What enabling or disabling starts from: the instance, its recipe and provider, whether it
    /// is enabled now, and the params (a copy: validated by the call).
    pub(crate) fn enable_target(&self, id: &str) -> Outcome<(Id, Option<usize>, bool)> {
        let index = self.index_of(id).ok_or_else(not_found)?;
        let slot = &self.slots[index];
        let provider = provider_of(&self.natives, &slot.instance.recipe_id)
            .map(|Provider::Native(provider)| provider);
        Ok((slot.instance.id, provider, slot.instance.enabled))
    }

    /// The recipe id and the params text of an instance, for a check of its settings.
    pub(crate) fn settings_of(&self, id: Id) -> Option<(String, Box<str>)> {
        let slot = &self.slots[self.slot_index(id)?];
        Some((
            slot.instance.recipe_id.clone(),
            slot.instance.params.clone(),
        ))
    }

    /// The instance is enabled or disabled (it passed its check when enabling). Disabling stops
    /// it (and tells); enabling leaves the start to the task.
    pub(crate) fn commit_enabled(&mut self, id: Id, enabled: bool) {
        let Some(index) = self.slot_index(id) else {
            return;
        };
        self.slots[index].instance.enabled = enabled;
        if !enabled {
            let slot = &mut self.slots[index];
            if stop_running(&mut self.cmds, slot) {
                self.interest_stale = true;
                RecipeEngine::announce_stopped(&self.live, slot);
            } else {
                RecipeEngine::announce_state_changed(&self.live, slot);
            }
            forget_state(slot);
            self.compact_listens();
        }
    }

    /// An enabled instance whose start failed, as a state change.
    pub(crate) fn announce_changed(&self, id: Id) {
        if let Some(index) = self.slot_index(id) {
            RecipeEngine::announce_state_changed(&self.live, &self.slots[index]);
        }
    }

    /// Settles' compaction after a group of changes.
    pub(crate) fn compacted(&mut self) {
        self.compact_listens();
    }

    // ---- Settling (spec 024, R4) ----

    /// Stops (if it runs) and disables the instance, with the reason in its log and the `error`
    /// event.
    pub(crate) fn disable_for(&mut self, id: Id, wall: u64, reason: &str) {
        let Some(index) = self.slot_index(id) else {
            return;
        };
        let slot = &mut self.slots[index];
        if stop_running(&mut self.cmds, slot) {
            self.interest_stale = true;
            RecipeEngine::announce_stopped(&self.live, slot);
        }
        slot.instance.enabled = false;
        forget_state(slot);
        let message = format!("Disabled: {reason}");
        RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Error, &message);
        let (id, recipe) = (slot.instance.id, &slot.instance.recipe_id);
        announce(&self.live, || EngineEvent::RecipeInstanceError {
            instance_id: id,
            recipe_id: recipe.clone(),
            error: reason.to_string(),
        });
    }

    /// A change of the home that can make an instance's settings stale is queued for the task
    /// (spec 099, R6), never run in the request: a change equal to one waiting is queued once, and
    /// one past `MAX_PENDING_SETTLES` is merged into the generic check of every instance (which
    /// disables an instance whose settings became invalid, rather than pruning what was deleted).
    pub(crate) fn request_settle(&mut self, change: Settle) {
        if self.slots.is_empty() {
            return;
        }
        if change == Settle::default() {
            // The generic check is run last, once, whatever came before it.
            self.settle_all = true;
            return;
        }
        // The name is cut: a pending change stays small.
        let mut pending = Vec::with_capacity(2);
        if let Some((id, name)) = change.equipment {
            pending.push(Pending::Equipment(
                id,
                cut(&name, MAX_SETTLE_NAME_BYTES).into(),
            ));
        }
        if let Some(zone) = change.zone {
            pending.push(Pending::Zone(zone));
        }
        for item in pending {
            if self.settles.contains(&item) {
                continue;
            }
            if self.settles.len() >= MAX_PENDING_SETTLES {
                log::warn!("recipes: settles over {MAX_PENDING_SETTLES}, merged");
                self.settle_all = true;
                self.settles_merged = self.settles_merged.saturating_add(1);
                continue;
            }
            if self.settles.capacity() == 0 {
                self.settles.reserve_exact(MAX_PENDING_SETTLES);
            }
            self.settles.push_back(item);
        }
    }

    /// The next settle to run, the generic check last.
    pub(crate) fn next_settle(&mut self) -> Option<Settle> {
        if let Some(pending) = self.settles.pop_front() {
            return Some(match pending {
                Pending::Equipment(id, name) => Settle {
                    equipment: Some((id, name.into_string())),
                    zone: None,
                },
                Pending::Zone(zone) => Settle {
                    equipment: None,
                    zone: Some(zone),
                },
            });
        }
        std::mem::take(&mut self.settle_all).then(Settle::default)
    }

    /// 4: the instances of a deleted zone go with it. True when one did.
    pub(crate) fn settle_zone(&mut self, zone: Id) -> bool {
        let zone = zone.to_string();
        let gone: Vec<Id> = self
            .slots
            .iter()
            .filter(|s| {
                serde_json::from_str::<Value>(&s.instance.params)
                    .ok()
                    .is_some_and(|p| p.get("zone").and_then(Value::as_str) == Some(&zone))
            })
            .map(|s| s.instance.id)
            .collect();
        let mut changed = false;
        for id in gone {
            changed |= self.delete(&id.to_string()).is_ok();
        }
        changed
    }

    /// 1: a deleted equipment leaves the settings, out of every `equipment` slot. The keys taken
    /// out of each instance's params (by instance), and whether any instance changed.
    pub(crate) fn settle_equipment(
        &mut self,
        gone: Id,
        name: &str,
        wall: u64,
    ) -> (Vec<(Id, Vec<String>)>, bool) {
        let gone = gone.to_string();
        let mut pruned_slots = Vec::new();
        let mut changed = false;
        for slot in &mut self.slots {
            let keys = match provider_of(&self.natives, &slot.instance.recipe_id) {
                Some(Provider::Native(p)) => self.natives[p].equipment_keys(),
                None => Vec::new(),
            };
            let Ok(mut params) = serde_json::from_str::<Value>(&slot.instance.params) else {
                continue;
            };
            let pruned = prune_equipment(&mut params, &keys, &gone);
            if pruned.is_empty() {
                continue;
            }
            // Shorter than the text it came from: it stays under `MAX_PARAMS_BYTES`.
            if let Ok(text) = serde_json::to_string(&params) {
                slot.instance.params = text.into_boxed_str();
            }
            pruned_slots.push((slot.instance.id, pruned));
            let message = format!("Equipment removed from settings: {name}");
            RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Warn, &message);
            changed = true;
        }
        (pruned_slots, changed)
    }

    /// 1b: what the recipe's own pruning of one instance needs (spec 028, R2); `None` for an
    /// instance of an unknown recipe, with params that are not JSON, or of a script recipe that
    /// failed (left alone).
    pub(crate) fn plan_prune(
        &self,
        id: Id,
        change: &Settle,
        pruned: Vec<String>,
    ) -> Option<PruneCall> {
        let index = self.slot_index(id)?;
        let slot = &self.slots[index];
        let Some(Provider::Native(provider)) = provider_of(&self.natives, &slot.instance.recipe_id)
        else {
            return None;
        };
        let params = serde_json::from_str::<Value>(&slot.instance.params).ok()?;
        let native = &self.natives[provider];
        if native.failure().is_some() {
            return None;
        }
        Some(PruneCall {
            call: CallPlan {
                id,
                provider,
                handle: slot.running.as_ref().map_or(0, |r| r.handle),
                names: native.names.clone(),
            },
            params,
            what: Change {
                equipment: change
                    .equipment
                    .as_ref()
                    .map(|(id, name)| ChangedEquipment {
                        id: id.to_string(),
                        name: name.clone(),
                    }),
                pruned,
            },
        })
    }

    /// The recipe pruned the params of an instance: they are kept, its lines logged. Whether a
    /// running instance restarts (only a lost light restarts one, a lost button is taken in
    /// place).
    pub(crate) fn apply_prune(&mut self, id: Id, pruned: Pruned, wall: u64) -> bool {
        let Some(index) = self.slot_index(id) else {
            return false;
        };
        let slot = &mut self.slots[index];
        // Shorter than the text it came from: it stays under `MAX_PARAMS_BYTES`.
        if let Ok(text) = serde_json::to_string(&pruned.params) {
            slot.instance.params = text.into_boxed_str();
        }
        let lines = pruned
            .lines
            .into_iter()
            .map(|line| (line.level, line.message))
            .collect();
        RecipeEngine::push_lines(slot, &mut self.next_log_id, wall, lines);
        pruned.restart
    }

    /// 2, 3: the instances to check again: the enabled ones whose recipe did not fail.
    pub(crate) fn needs_check(&self, id: Id) -> bool {
        let Some(index) = self.slot_index(id) else {
            return false;
        };
        let slot = &self.slots[index];
        if !slot.instance.enabled {
            return false;
        }
        // The instances of a script recipe that failed are left alone.
        !matches!(
            provider_of(&self.natives, &slot.instance.recipe_id),
            Some(Provider::Native(provider)) if self.natives[provider].failure().is_some()
        )
    }

    /// What the check of an instance leads to (its validation `result`): see `Checked`.
    pub(crate) fn apply_check(
        &mut self,
        id: Id,
        result: Result<(), RecipeError>,
        restart: bool,
        wall: u64,
        mono: u64,
    ) -> Checked {
        let Some(index) = self.slot_index(id) else {
            return Checked::Nothing;
        };
        match result {
            Err(error) if error.kind == ErrorKind::Recipe => {
                if let Some(Provider::Native(provider)) =
                    provider_of(&self.natives, &self.slots[index].instance.recipe_id)
                {
                    self.fail_script(provider, error.message, wall, mono);
                }
                Checked::Nothing
            }
            Err(error) => {
                self.disable_for(id, wall, &error.message);
                Checked::Disabled
            }
            Ok(()) if restart && self.slots[index].running.is_some() => {
                let slot = &mut self.slots[index];
                stop_running(&mut self.cmds, slot);
                self.interest_stale = true;
                RecipeEngine::announce_stopped(&self.live, slot);
                Checked::Restart
            }
            Ok(()) => Checked::Refresh,
        }
    }

    /// 4: what a running instance that is kept needs to follow the home as it is now: its recipe
    /// takes again what it resolved from the home.
    pub(crate) fn plan_refresh(&self, id: Id) -> Option<RefreshCall> {
        let index = self.slot_index(id)?;
        let slot = &self.slots[index];
        slot.running.as_ref()?;
        let params = serde_json::from_str::<Value>(&slot.instance.params).ok()?;
        Some(RefreshCall {
            call: self.plan_call(id)?,
            params,
        })
    }

    /// A refresh's answer: a failure leaves the instance as it was; one of the recipe as a whole
    /// fails the recipe.
    pub(crate) fn apply_refresh(
        &mut self,
        call: &CallPlan,
        result: Result<Update, RecipeError>,
        lines: Vec<(Level, String)>,
        wall: u64,
        mono: u64,
    ) {
        let Some(index) = self.slot_index(call.id) else {
            return;
        };
        let still = self.still(call);
        let slot = &mut self.slots[index];
        RecipeEngine::push_lines(slot, &mut self.next_log_id, wall, lines);
        if !still {
            log::debug!(
                "recipes: refresh of {} found the instance changed, dropped",
                call.id
            );
            return;
        }
        match result {
            Ok(update) => {
                if let Some(running) = slot.running.as_mut() {
                    slot.unsaved |= update.state.is_some();
                    if let Some(listen) = &update.listen {
                        running.listen = self.listens.indexes(listen);
                        self.interest_stale = true;
                    }
                }
            }
            Err(error) if error.kind == ErrorKind::Recipe => {
                self.fail_script(call.provider, error.message, wall, mono);
            }
            Err(error) => log::warn!(
                "recipe instance {}: refresh failed: {}",
                slot.instance.id,
                error.message
            ),
        }
    }

    // ---- Events and time ----

    /// An event is a delivery to wait for, unless nobody runs (then it goes to nobody). Past
    /// `MAX_CARRIED_EVENTS` the oldest waiting is dropped, counted and logged.
    pub(crate) fn accept_events(&mut self, events: Vec<Event>) {
        for event in events {
            if !self.any_running() {
                continue;
            }
            if self.carry.len() >= MAX_CARRIED_EVENTS {
                self.carry.pop_front();
                self.dropped = self.dropped.saturating_add(1);
                log::warn!("recipes: carried events over {MAX_CARRIED_EVENTS}, the oldest dropped");
            }
            self.carry.push_back(Carried {
                event,
                resume: None,
            });
        }
    }

    /// The next delivery, in the order the events came: the first running instance that listens to
    /// the event of the oldest one waiting. The entry goes on after that instance, or ends with it.
    pub(crate) fn plan_delivery(&mut self) -> Option<Delivery> {
        loop {
            let Some(entry) = self.carry.front() else {
                // Nothing waits: the room the queue grew to is given back (a burst of events left
                // it large, and it would keep that for good).
                self.carry.shrink_to_fit();
                return None;
            };
            if !self.any_running() {
                self.carry.pop_front();
                continue;
            }
            let from = match &entry.resume {
                None => 0,
                Some((id, place)) => {
                    let place = (*place).min(self.slots.len());
                    if self.slots.get(place).is_some_and(|s| s.instance.id == *id) {
                        place
                    } else {
                        self.slots
                            .iter()
                            .position(|s| s.instance.id == *id)
                            .unwrap_or(place)
                    }
                }
            };
            let found = (from..self.slots.len()).find(|index| {
                self.slots[*index]
                    .running
                    .as_ref()
                    .is_some_and(|running| self.listens_to(running, &entry.event))
            });
            let Some(index) = found else {
                self.carry.pop_front();
                continue;
            };
            let id = self.slots[index].instance.id;
            let next = self
                .slots
                .get(index + 1)
                .map(|slot| (slot.instance.id, index + 1));
            let event = sdk_event(&entry.event);
            match next {
                Some(next) => {
                    if let Some(entry) = self.carry.front_mut() {
                        entry.resume = Some(next);
                    }
                }
                None => {
                    self.carry.pop_front();
                }
            }
            if let Some(call) = self.plan_call(id) {
                return Some(Delivery { call, event });
            }
        }
    }

    /// True when the running instance listens to the event (what its last call said).
    fn listens_to(&self, running: &Running, event: &Event) -> bool {
        use super::Wanted;
        running
            .listen
            .iter()
            .filter_map(|i| self.listens.entries.get(usize::from(*i)))
            .any(|wanted| match (wanted, event) {
                (Wanted::Zone(zone), Event::Zone { zone: z, .. }) => zone == z,
                (
                    Wanted::Equipment(equipment, alias),
                    Event::Equipment {
                        equipment: e,
                        alias: a,
                        ..
                    },
                ) => equipment == e && alias == a,
                (
                    Wanted::Device(device, key),
                    Event::Device {
                        device: d, key: k, ..
                    },
                ) => device == d && **key == **k,
                _ => false,
            })
    }

    /// What a call into a running instance (an event, a tick) left. A call that returns a new
    /// state is a `recipe.instance.state.changed` and leaves the instance unsaved, one that
    /// returns a listen set replaces the cached one (the engine keeps no state, spec 098); the
    /// lines it logged go to the instance's log; a failure is logged and never stops the others; a
    /// failure of the recipe as a whole fails it (`fail_script`). Dropped, bar the lines, when the
    /// instance no longer runs as the plan saw it.
    pub(crate) fn apply_call(
        &mut self,
        call: &CallPlan,
        result: Result<Option<Update>, RecipeError>,
        lines: Vec<(Level, String)>,
        wall: u64,
        mono: u64,
    ) {
        let Some(index) = self.slot_index(call.id) else {
            return;
        };
        let still = self.still(call);
        let slot = &mut self.slots[index];
        RecipeEngine::push_lines(slot, &mut self.next_log_id, wall, lines);
        if !still {
            log::debug!(
                "recipes: a call into {} found the instance changed, intentions dropped",
                call.id
            );
            return;
        }
        let Some(running) = slot.running.as_mut() else {
            return;
        };
        let mut failure = None;
        let error = match result {
            Ok(Some(update)) => {
                // A write of a state key is `recipe.instance.state.changed`.
                if let Some(state) = update.state.as_deref() {
                    let mark = watched(state);
                    if mark != slot.watched {
                        slot.watched = mark;
                        slot.urgent = true;
                    }
                    let (id, recipe) = (slot.instance.id, &slot.instance.recipe_id);
                    announce(&self.live, || EngineEvent::RecipeInstanceStateChanged {
                        instance_id: id,
                        recipe_id: recipe.clone(),
                    });
                    slot.unsaved = true;
                }
                // A call that changed only the state leaves the listen set, and the home's
                // interest, as they were.
                if let Some(listen) = &update.listen {
                    running.listen = self.listens.indexes(listen);
                    self.interest_stale = true;
                }
                None
            }
            Ok(None) => None,
            Err(error) if error.kind == ErrorKind::Recipe => {
                failure = Some(error.message);
                None
            }
            Err(error) => Some(error.message),
        };
        if let Some(error) = error {
            log::error!("recipe instance {}: {error}", slot.instance.id);
            let message = format!("Error: {error}");
            RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Error, &message);
        }
        if let Some(reason) = failure {
            self.fail_script(call.provider, reason, wall, mono);
        }
    }

    // ---- The home's own writes ----

    /// A mode's recipe actions, for the task; `false` when it is refused (a ninth pair of a mode
    /// and a zone). The latest activation wins, as in Sowel: a run of the same mode (or pair)
    /// already waiting is withdrawn and the new one goes to the back, an activation also
    /// withdrawing its mode's waiting pairs (it covers them).
    pub(crate) fn request_mode_run(&mut self, run: ModeRun) -> bool {
        let same = |w: &PendingRun| {
            matches!(w, PendingRun::Mode(w)
                if w.mode == run.mode && (run.zone.is_none() || w.zone == run.zone))
        };
        let pairs = self
            .writes
            .iter()
            .filter(|w| matches!(w, PendingRun::Mode(ModeRun { zone: Some(_), .. })) && !same(w))
            .count();
        if run.zone.is_some() && pairs >= MAX_PENDING_PAIRS {
            return false;
        }
        self.writes.retain(|w| !same(w));
        if self.writes.len() >= MAX_PENDING_WRITES {
            return false;
        }
        self.writes.push_back(PendingRun::Mode(run));
        true
    }

    /// A write of its own, for the tests of the task.
    #[cfg(test)]
    pub(crate) fn request_direct(&mut self, write: InternalWrite) {
        self.writes.push_back(PendingRun::Direct(write));
    }

    /// The settles waiting for the task (the generic check counts as one).
    pub fn settles_waiting(&self) -> usize {
        self.settles.len() + usize::from(self.settle_all)
    }

    /// The writes of the home itself waiting for the task.
    pub fn writes_waiting(&self) -> usize {
        self.writes.len()
    }

    pub(crate) fn next_pending_run(&mut self) -> Option<PendingRun> {
        self.writes.pop_front()
    }

    /// The units waiting for the recipes' task apart from the events still in the home's queue:
    /// deliveries, settles, starts and writes of the home's own (the box's liveness counter reads it
    /// with the events).
    pub fn units_waiting(&self) -> usize {
        let to_start: usize = self
            .natives
            .iter()
            .filter_map(|native| native.script.as_ref())
            .map(|meta| meta.to_start.len())
            .sum();
        self.carry.len()
            + self.settles.len()
            + usize::from(self.settle_all)
            + self.writes.len()
            + to_start
    }
}
