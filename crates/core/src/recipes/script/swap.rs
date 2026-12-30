//! What the engine does with an installed script recipe (spec 042): find it, replace its context
//! while keeping its instances, remove it, start the instances kept for it. The context of a
//! recipe is dropped before a new one is made, so the memory of the old one is free for the new
//! one (R4.1 counts it as freed). Since spec 099 the engine's half is bookkeeping (the home's
//! lock), and the recipes' task does the rest: the context is made, dropped and swapped with no
//! lock held, the engine told in a short section after each.

use std::sync::Arc;

use super::files;
use super::load::{self, Rules};
use super::{ScriptRuntimes, ScriptSummary, SharedRuntime, rebuild_installed};
use crate::failure::{Failure, Outcome};
use crate::live::EngineEvent;
use crate::recipes::locked_host::HomeAccess;
use crate::recipes::task::RecipeTask;
use crate::recipes::{
    Failed, Level, Native, RecipeEngine, RunnerCmd, ScriptClock, ScriptSource, announce,
    provider_of, stop_running,
};
use crate::update::Version;

/// What an update leaves to finish: the old file's version, kept until the new one is written, so
/// that a write that fails can put it back (the old file itself stays on the storage, and is read
/// again).
#[derive(Debug, Clone)]
pub struct Replaced {
    pub old_version: Version,
    pub summary: ScriptSummary,
}

/// Why an update did not happen.
#[derive(Debug)]
pub enum UpdateFailure {
    /// No installed script has that id.
    NotInstalled,
    /// The memory rule refused the new runtime (409); the old one is loaded again (`old`).
    Refused {
        reason: String,
        old: Result<(), String>,
    },
    /// The new file does not load (400); the old one is loaded again (`old`: `Err` with its
    /// reason when it does not load either, the recipe is then failed).
    DoesNotLoad {
        reason: String,
        old: Result<(), String>,
    },
}

impl RecipeEngine {
    /// The index of the script recipe with this id.
    fn script_provider(&self, id: &str) -> Option<usize> {
        let index = provider_of(&self.natives, id).map(|crate::recipes::Provider::Native(i)| i)?;
        self.natives[index].is_script().then_some(index)
    }

    /// The version of the installed script with this id; `None` for any other recipe.
    pub fn installed_version(&self, id: &str) -> Option<Version> {
        let index = self.script_provider(id)?;
        match self.natives[index].script.as_ref()?.source {
            ScriptSource::Installed { version } => Some(version),
            ScriptSource::BuiltIn => None,
        }
    }

    /// True when a recipe the program carries (a native recipe, or a script given by
    /// `--recipe-script`) has this id.
    pub fn is_built_in(&self, id: &str) -> bool {
        match provider_of(&self.natives, id) {
            None => false,
            Some(crate::recipes::Provider::Native(index)) => {
                let native = &self.natives[index];
                native
                    .script
                    .as_ref()
                    .is_none_or(|meta| meta.source == ScriptSource::BuiltIn)
            }
        }
    }

    /// The installed scripts, in load order: id and version.
    pub fn installed_scripts(&self) -> Vec<(String, Version)> {
        self.natives
            .iter()
            .filter_map(|native| {
                let meta = native.script.as_ref()?;
                match meta.source {
                    ScriptSource::Installed { version } => {
                        Some((native.names.id.to_string(), version))
                    }
                    ScriptSource::BuiltIn => None,
                }
            })
            .collect()
    }

    /// How many script recipes are loaded, of any origin.
    pub fn script_count(&self) -> usize {
        self.natives.iter().filter(|n| n.is_script()).count()
    }

    /// The rows of `GET /system/resources`: one per script recipe, in load order, the counters as
    /// the task last published them.
    pub(crate) fn script_rows(&self) -> Vec<ScriptRow> {
        let figures = self.figures();
        self.natives
            .iter()
            .enumerate()
            .filter_map(|(index, native)| {
                let meta = native.script.as_ref()?;
                let stats = figures.scripts.get(index).copied().unwrap_or_default();
                let id = native.names.id.to_string();
                let instances = self
                    .slots
                    .iter()
                    .filter(|slot| slot.instance.recipe_id == id)
                    .count();
                Some(ScriptRow {
                    version: meta.declared.clone(),
                    installed: matches!(meta.source, ScriptSource::Installed { .. }),
                    failed: meta.failed.as_ref().map(|f| f.reason.clone()),
                    held: stats.held,
                    limit: meta.limit,
                    instances,
                    calls: stats.calls,
                    average_us: stats.total_us.checked_div(stats.calls).unwrap_or(0),
                    max_us: stats.max_us,
                    id,
                })
            })
            .collect()
    }

    /// The recipe id at a place of the list.
    pub(crate) fn recipe_id_at(&self, provider: usize) -> Option<String> {
        self.natives.get(provider).map(|n| n.names.id.to_string())
    }

    /// Stops the running instances of a recipe, keeping them (enabled, written). The recipe
    /// forgets each (a command for the task).
    fn stop_instances_of(&mut self, provider: usize) {
        for slot in &mut self.slots {
            if slot.running.as_ref().map(|r| r.provider) == Some(provider)
                && stop_running(&mut self.cmds, slot)
            {
                RecipeEngine::announce_stopped(&self.live, slot);
            }
        }
        self.interest_stale = true;
        self.compact_listens();
    }

    /// Takes an installed script out: its instances stop and stay (`Recipe not found: <id>` in
    /// their log when `log`), the runtime is dropped (the task does it), the other recipes keep
    /// running. False when no script has that id.
    pub fn remove_script(&mut self, id: &str, wall: u64, log: bool) -> bool {
        let Some(index) = self.script_provider(id) else {
            return false;
        };
        let message = format!("Recipe not found: {id}");
        // Only the instances of this recipe run on its runtime: stop those, leave the others.
        for slot in &mut self.slots {
            if slot.running.as_ref().map(|r| r.provider) == Some(index)
                && stop_running(&mut self.cmds, slot)
            {
                RecipeEngine::announce_stopped(&self.live, slot);
            }
            if log && slot.instance.recipe_id == id {
                RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Error, &message);
            }
        }
        self.natives.remove(index);
        self.cmds.push(RunnerCmd::Remove { provider: index });
        // The recipes after it moved up one place.
        for slot in &mut self.slots {
            if let Some(running) = slot.running.as_mut()
                && running.provider > index
            {
                running.provider -= 1;
            }
        }
        self.interest_stale = true;
        self.compact_listens();
        true
    }

    /// A recipe's description after its runtime was put in place: its definition, where it came
    /// from, its limit.
    fn install_meta(
        &mut self,
        provider: usize,
        info: Arc<str>,
        version: Version,
        runtimes: &Arc<dyn ScriptRuntimes>,
    ) {
        let native = &mut self.natives[provider];
        native.names = Native::names_of_text(&info);
        native.info = info;
        if let Some(meta) = native.script.as_mut() {
            meta.source = ScriptSource::Installed { version };
            meta.declared = Some(version.to_string());
            meta.limit = runtimes.share_limit();
            meta.failed = None;
            meta.restarts.clear();
            meta.to_start.clear();
        }
    }

    /// The old file did not load either: the recipe is failed as in spec 041 (its instances said
    /// so, the restart from the old file).
    fn fail_old(
        &mut self,
        provider: usize,
        old_version: Version,
        reason: &str,
        wall: u64,
        mono: u64,
    ) {
        let native = &mut self.natives[provider];
        let id = native.names.id.to_string();
        if let Some(meta) = native.script.as_mut() {
            meta.source = ScriptSource::Installed {
                version: old_version,
            };
            meta.failed = Some(Failed {
                since: mono,
                reason: reason.to_string(),
            });
        }
        self.forget_when_no_restart_is_left(provider, mono);
        log::error!("script recipe {id} failed: {reason}");
        let message = format!("Script recipe failed: {reason}");
        for slot in &mut self.slots {
            if slot.instance.recipe_id == id {
                RecipeEngine::push_log(slot, &mut self.next_log_id, wall, Level::Error, &message);
                if slot.instance.enabled {
                    let (instance_id, recipe_id) = (slot.instance.id, &slot.instance.recipe_id);
                    announce(&self.live, || EngineEvent::RecipeInstanceError {
                        instance_id,
                        recipe_id: recipe_id.clone(),
                        error: message.clone(),
                    });
                }
            }
        }
    }
}

impl RecipeTask {
    /// Loads a script recipe: the context is made with no lock held, the engine told in a short
    /// section, the runners given the recipe at the same index. `Script recipe invalid: <reason>`.
    pub fn load_script_as<H: HomeAccess>(
        &mut self,
        home: &H,
        source: &str,
        runtimes: Arc<dyn ScriptRuntimes>,
        clock: ScriptClock,
        origin: ScriptSource,
    ) -> Result<ScriptSummary, String> {
        let made = self.timed(|runners| runners.make_script(source, runtimes, clock, origin))?;
        let registered = self.locked(home, |h| h.engine().add_script(made.kept));
        if let Err(reason) = registered {
            return Err(format!("Script recipe invalid: {reason}"));
        }
        self.runners.push(Box::new(made.recipe), Some(made.rebuild));
        self.publish();
        Ok(made.summary)
    }

    /// The memory rule (409), then the script's own checks (400), and the version the signed
    /// header gives (400): a new installed recipe's load (R3.4). Its instances are not started:
    /// the file is written first.
    pub fn install_load<H: HomeAccess>(
        &mut self,
        home: &H,
        id: &str,
        source: &str,
        version: Version,
        runtimes: &Arc<dyn ScriptRuntimes>,
        clock: &ScriptClock,
    ) -> Outcome<ScriptSummary> {
        let limit = runtimes.memory_limit();
        if let Some(reason) = self.locked(home, |h| h.memory_refusal(id, limit)) {
            return Err(Failure::new(409, reason));
        }
        self.load_script_as(
            home,
            source,
            Arc::clone(runtimes),
            Arc::clone(clock),
            ScriptSource::Installed { version },
        )
        .map_err(|reason| Failure::new(400, reason))
    }

    /// The file is written: the instances kept for the recipe start if they are enabled, a refused
    /// file of that id is no more. The recipe's definition.
    pub fn install_commit<H: HomeAccess>(
        &mut self,
        home: &H,
        id: &str,
        wall: u64,
    ) -> Option<String> {
        self.locked(home, |h| {
            h.install_registered(id, wall);
            // The recipe may have been away for days: no window kept from before is ended.
            h.engine().forget_states_of(id);
        });
        self.start_recipe_instances(home, id, "Failed to start");
        self.locked(home, |h| h.engine().recipe_info_text(id))
    }

    /// The file could not be written: the recipe is unloaded again.
    pub fn install_abort<H: HomeAccess>(&mut self, home: &H, id: &str, wall: u64) {
        self.remove_script(home, id, wall, false);
    }

    /// The new file is written: the instances start again with their settings.
    pub fn update_commit<H: HomeAccess>(
        &mut self,
        home: &H,
        id: &str,
        wall: u64,
    ) -> Option<String> {
        self.locked(home, |h| h.update_registered(id, wall));
        self.start_recipe_instances(home, id, "Failed to restart");
        self.locked(home, |h| h.engine().recipe_info_text(id))
    }

    /// An uninstall (R3.6): the runtime is dropped and the instances of the recipe stay, stopped,
    /// with `Recipe not found: <id>` in their log (as Sowel's uninstall, which only unloads the
    /// plugin and removes its files); a reinstall of the id starts them again. A refused file of
    /// that id is forgotten. The file is the job's to remove.
    pub fn uninstall_step<H: HomeAccess>(&mut self, home: &H, id: &str, wall: u64) {
        self.remove_script(home, id, wall, true);
        self.locked(home, |h| h.uninstall_registered(id));
    }

    /// Takes an installed script out of both sides (an uninstall, an abort).
    pub fn remove_script<H: HomeAccess>(
        &mut self,
        home: &H,
        id: &str,
        wall: u64,
        log: bool,
    ) -> bool {
        let removed = self.locked(home, |h| h.engine().remove_script(id, wall, log));
        self.publish();
        removed
    }

    /// Puts the runtime of a recipe in place, both sides.
    #[allow(clippy::too_many_arguments)]
    fn install_runtime<H: HomeAccess>(
        &mut self,
        home: &H,
        provider: usize,
        recipe: Box<dyn solite_recipe_sdk::Recipe + Send>,
        info: Arc<str>,
        version: Version,
        runtimes: &Arc<dyn ScriptRuntimes>,
        shared: &Arc<SharedRuntime>,
    ) {
        let id = self
            .locked(home, |h| h.engine().recipe_id_at(provider))
            .unwrap_or_default();
        let rebuild = rebuild_installed(&id, version, &self.runners.trust, shared);
        if let Some(slot) = self.runners.slots.get_mut(provider) {
            slot.recipe = Some(recipe);
            slot.rebuild = Some(rebuild);
        }
        self.locked(home, |h| {
            h.engine().install_meta(provider, info, version, runtimes);
        });
        self.publish();
    }

    /// Loads the old file again; when it does not load either, the recipe is failed as in spec
    /// 041 (its instances stopped with the reason, the restart from the old file).
    fn reload_old<H: HomeAccess>(
        &mut self,
        home: &H,
        provider: usize,
        old_version: Version,
        runtimes: &Arc<dyn ScriptRuntimes>,
        clock: &ScriptClock,
    ) -> Result<(), String> {
        let (wall, mono) = self.now();
        let shared = self.runners.shared_runtime(runtimes, clock)?;
        let id = self
            .locked(home, |h| h.engine().recipe_id_at(provider))
            .unwrap_or_default();
        let trust = self.runners.trust.clone();
        let loaded = self.timed(|_| {
            files::installed_source(&trust, &id, old_version)
                .and_then(|source| load::load(&source, &shared, Rules::INSTALLED))
        });
        match loaded {
            Ok((recipe, _)) => {
                let info = recipe.info_arc();
                self.install_runtime(
                    home,
                    provider,
                    Box::new(recipe),
                    info,
                    old_version,
                    runtimes,
                    &shared,
                );
                Ok(())
            }
            Err(reason) => {
                if let Some(slot) = self.runners.slots.get_mut(provider) {
                    slot.recipe = None;
                    slot.rebuild = Some(rebuild_installed(&id, old_version, &trust, &shared));
                }
                let message = reason.clone();
                self.locked(home, |h| {
                    h.engine()
                        .fail_old(provider, old_version, &message, wall, mono);
                });
                self.publish();
                Err(reason)
            }
        }
    }

    /// Replaces the runtime of an installed script by one made from `source` (spec 042 R3.5): the
    /// instances stop (kept, enabled), the old runtime is dropped, the memory rule is asked (with
    /// the old runtime's memory free), the new file is loaded. The instances are not started: the
    /// caller writes the file first, then starts them (`start_recipe_instances`), or gives the old
    /// file back with `update_abort`.
    pub fn replace_script<H: HomeAccess>(
        &mut self,
        home: &H,
        id: &str,
        source: &str,
        version: Version,
        runtimes: &Arc<dyn ScriptRuntimes>,
        clock: &ScriptClock,
    ) -> Result<Replaced, UpdateFailure> {
        let found = self.locked(home, |h| {
            let engine = h.engine();
            engine
                .script_provider(id)
                .zip(engine.installed_version(id))
                .inspect(|(provider, _)| engine.stop_instances_of(*provider))
        });
        let Some((provider, old_version)) = found else {
            return Err(UpdateFailure::NotInstalled);
        };
        // The old runtime goes first: its memory is free for the new one.
        if let Some(slot) = self.runners.slots.get_mut(provider) {
            slot.recipe = None;
        }
        self.publish();
        let limit = runtimes.memory_limit();
        if let Some(reason) = self.locked(home, |h| h.memory_refusal(id, limit)) {
            let old = self.reload_old(home, provider, old_version, runtimes, clock);
            return Err(UpdateFailure::Refused { reason, old });
        }
        let shared = self
            .runners
            .shared_runtime(runtimes, clock)
            .map_err(|reason| UpdateFailure::DoesNotLoad {
                reason,
                old: Ok(()),
            })?;
        let loaded = self.timed(|_| {
            load::load(source, &shared, Rules::INSTALLED).and_then(|(recipe, summary)| {
                let declared =
                    Native::names_of_text(&solite_recipe_sdk::Recipe::info_text(&recipe)).id;
                if &*declared != id {
                    return Err(format!("id {declared} differs from {id}"));
                }
                if summary.version.as_deref().and_then(Version::parse) != Some(version) {
                    return Err("version differs from the signed one".to_string());
                }
                Ok((recipe, summary))
            })
        });
        match loaded {
            Ok((recipe, summary)) => {
                let info = recipe.info_arc();
                self.install_runtime(
                    home,
                    provider,
                    Box::new(recipe),
                    info,
                    version,
                    runtimes,
                    &shared,
                );
                Ok(Replaced {
                    old_version,
                    summary,
                })
            }
            Err(reason) => {
                let old = self.reload_old(home, provider, old_version, runtimes, clock);
                let reason = if reason == "version differs from the signed one" {
                    reason
                } else {
                    format!("Script recipe invalid: {reason}")
                };
                Err(UpdateFailure::DoesNotLoad { reason, old })
            }
        }
    }

    /// Swaps the runtime of an installed recipe for a new file's (R3.5): the instances stop, the
    /// old runtime goes, the memory rule (409), the new file loads (400). When it does not, the old
    /// file is loaded again and its instances start; when the old one does not load either the
    /// recipe is failed and the answer is 500 with both reasons.
    pub fn update_swap<H: HomeAccess>(
        &mut self,
        home: &H,
        id: &str,
        source: &str,
        version: Version,
        runtimes: &Arc<dyn ScriptRuntimes>,
        clock: &ScriptClock,
    ) -> Outcome<Replaced> {
        let result = self.replace_script(home, id, source, version, runtimes, clock);
        match result {
            Ok(replaced) => Ok(replaced),
            Err(UpdateFailure::NotInstalled) => {
                Err(Failure::new(404, format!("Recipe not found: {id}")))
            }
            Err(UpdateFailure::Refused { reason, old }) => match old {
                Ok(()) => {
                    self.start_recipe_instances(home, id, "Failed to restart");
                    Err(Failure::new(409, reason))
                }
                Err(old_reason) => Err(Failure::new(
                    500,
                    format!("{reason}; the old version does not load again: {old_reason}"),
                )),
            },
            Err(UpdateFailure::DoesNotLoad { reason, old }) => match old {
                Ok(()) => {
                    self.start_recipe_instances(home, id, "Failed to restart");
                    Err(Failure::new(400, reason))
                }
                Err(old_reason) => Err(Failure::new(
                    500,
                    format!("{reason}; the old version does not load again: {old_reason}"),
                )),
            },
        }
    }

    /// Gives the old file back after the new one could not be written: the new runtime is dropped
    /// and the old one loaded again, its instances started. `Err` with the reason when the old
    /// file does not load again either.
    pub fn update_abort<H: HomeAccess>(
        &mut self,
        home: &H,
        id: &str,
        replaced: &Replaced,
        runtimes: &Arc<dyn ScriptRuntimes>,
        clock: &ScriptClock,
    ) -> Result<(), String> {
        let found = self.locked(home, |h| {
            let engine = h.engine();
            engine
                .script_provider(id)
                .inspect(|provider| engine.stop_instances_of(*provider))
        });
        let Some(provider) = found else {
            return Ok(());
        };
        if let Some(slot) = self.runners.slots.get_mut(provider) {
            slot.recipe = None;
        }
        self.publish();
        let restored = self.reload_old(home, provider, replaced.old_version, runtimes, clock);
        if restored.is_ok() {
            self.start_recipe_instances(home, id, "Failed to restart");
        }
        restored
    }
}

/// One row of `GET /system/resources`.
#[derive(Debug, Clone)]
pub(crate) struct ScriptRow {
    pub id: String,
    pub version: Option<String>,
    pub installed: bool,
    /// The reason it failed, when it did.
    pub failed: Option<String>,
    pub held: usize,
    pub limit: usize,
    pub instances: usize,
    pub calls: u64,
    pub average_us: u64,
    pub max_us: u64,
}
