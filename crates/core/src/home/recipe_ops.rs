//! The home's side of recipes (spec 012): the engine it holds, the events it hands over, the
//! changes made through the API, and what is written to `recipes.json`.

use serde_json::Value;

use super::events::EventQueue;
use super::{Home, ListCursor};
use crate::devices::Id;
use crate::failure::{Failure, Outcome};
use crate::recipes::locked_host::CallContext;
use crate::recipes::units::InternalWrite;
use crate::recipes::{QueueFigures, RecipeEngine, Settle};

impl Home {
    /// The recipe instances, with their logs. The recipes themselves are not here: the recipes'
    /// task owns them (spec 099), and what it changes reaches the home through `engine`.
    pub fn recipes(&self) -> &RecipeEngine {
        &self.recipes
    }

    /// The engine side of the recipes, for the recipes' task and the home's own changes.
    pub(crate) fn engine(&mut self) -> &mut RecipeEngine {
        &mut self.recipes
    }

    /// The counters of the script recipes loaded, for the box's `scripts:` line.
    pub fn script_stats(&self) -> Vec<(String, solite_recipe_sdk::RunStats)> {
        self.recipes.script_stats()
    }

    /// Loads a script recipe (spec 041): `GET /recipes` lists it from then on. The context is made
    /// by the runners (the recipes' task's), the description kept here. For the boot and the tools
    /// that no thread shares; the program installs through the recipe jobs (the task does it
    /// with no lock held). The error is `Script recipe invalid: <reason>`.
    #[cfg(feature = "script-recipes")]
    pub fn load_script_recipe(
        &mut self,
        runners: &mut crate::recipes::runners::RecipeRunners,
        source: &str,
        runtimes: std::sync::Arc<dyn crate::recipes::script::ScriptRuntimes>,
        clock: crate::recipes::ScriptClock,
    ) -> Result<crate::recipes::script::ScriptSummary, String> {
        runners.load_script(&mut self.recipes, source, runtimes, clock)
    }

    /// Loads a script as an installed one, its source not kept (spec 058), for the memory
    /// measures; the program installs through the recipe jobs and the boot load.
    #[doc(hidden)]
    #[cfg(feature = "script-recipes")]
    pub fn load_installed_script_recipe(
        &mut self,
        runners: &mut crate::recipes::runners::RecipeRunners,
        source: &str,
        version: crate::update::Version,
        runtimes: std::sync::Arc<dyn crate::recipes::script::ScriptRuntimes>,
        clock: crate::recipes::ScriptClock,
    ) -> Result<crate::recipes::script::ScriptSummary, String> {
        runners.load_script_as(
            &mut self.recipes,
            source,
            runtimes,
            clock,
            crate::recipes::ScriptSource::Installed { version },
        )
    }

    /// Unloads a script recipe (the QEMU phase makes room for the eight of spec 058); the program
    /// removes installed ones through the recipe jobs.
    #[doc(hidden)]
    #[cfg(feature = "script-recipes")]
    pub fn unload_script_recipe(
        &mut self,
        runners: &mut crate::recipes::runners::RecipeRunners,
        id: &str,
    ) -> bool {
        runners.unload_script(&mut self.recipes, id, 0, false)
    }

    /// Where the installed scripts' files are read again (spec 058): their source is not kept.
    #[cfg(feature = "script-recipes")]
    pub fn set_script_files(
        &mut self,
        files: std::sync::Arc<dyn crate::recipes::script::ScriptFiles>,
    ) {
        self.recipes.set_script_files(files);
    }

    /// The events waiting for the engine.
    pub fn events(&self) -> &EventQueue {
        &self.events
    }

    /// The units waiting for the recipes' task: the events in the home's queue and what the engine
    /// side holds (deliveries, settles, starts, the home's own writes).
    pub fn recipe_units_waiting(&self) -> usize {
        self.events.len() + self.recipes.units_waiting()
    }

    /// What a call into a recipe needs of the home that it must not read during the call (spec
    /// 099, R3): the clocks, the time zone rules and the sunlight of the moment.
    pub(crate) fn call_context(&self, mono: u64, wall: u64) -> CallContext {
        CallContext {
            mono,
            wall,
            zone: self.settings().time_zone(),
            sun: self.sunlight(wall),
        }
    }

    /// The events waiting go to the recipe engine's queue of deliveries, which the recipes' task
    /// serves one at a time (spec 099): the radio's loop no longer runs recipes.
    pub(crate) fn feed_recipes(&mut self) {
        let events = self.events.take();
        self.recipes.accept_events(events);
    }

    /// What the running instances listen to is read again when it changed (an instance started,
    /// stopped or failed, a call left a new listen set).
    pub(crate) fn recipes_synced(&mut self) {
        if self.recipes.take_interest_stale() {
            self.interest = self.recipes.interest();
        }
    }

    /// The figures of the recipes' queues (`GET /system/resources`, `recipeQueue`).
    pub fn recipe_queue(&self) -> QueueFigures {
        self.recipes
            .queue_figures(self.events.len(), self.events.dropped())
    }

    /// A mode's action on an instance (spec 061): queued for the recipes' task, which runs it as
    /// it runs an API write; nobody waits for the answer. 404 for an id that is not one.
    pub(crate) fn queue_recipe_enabled(&mut self, id: &str, enabled: bool) -> Outcome<()> {
        let id = Id::parse(id).ok_or_else(|| Failure::new(404, "Instance not found"))?;
        self.recipes
            .request_write(InternalWrite::SetEnabled { id, enabled });
        Ok(())
    }

    /// The same for new params: kept as text, 400 when they are too large or nested too deeply
    /// (as the route's check does before any recipe sees them).
    pub(crate) fn queue_recipe_params(&mut self, id: &str, params: Value) -> Outcome<()> {
        let id = Id::parse(id).ok_or_else(|| Failure::new(404, "Instance not found"))?;
        let text = crate::recipes::params_text(&params)
            .ok_or_else(|| Failure::new(400, "Invalid params: params too large"))?;
        crate::recipes::check_depth(&params)?;
        self.recipes
            .request_write(InternalWrite::Update { id, params: text });
        Ok(())
    }

    /// Stops and forgets an instance, in the home's own change (the factory reset): the recipe
    /// is told by the task before anything else (`RunnerCmd`), the instance is gone at once.
    pub fn delete_recipe_instance(&mut self, id: &str) -> Outcome<()> {
        self.recipes.delete(id)?;
        self.recipes_changed = true;
        self.recipes_synced();
        Ok(())
    }

    /// Queues the settling of the instances after a change of the home that can make their
    /// settings stale (spec 024, R4): the recipes' task runs it a few milliseconds later (spec
    /// 099, R6). Never fails.
    #[doc(hidden)]
    pub fn settle_recipes(&mut self, change: Settle, _wall: u64) {
        self.recipes.request_settle(change);
    }

    /// The instances read from storage, not started yet (the task's `start_all`).
    pub fn load_recipes(&mut self, list: Vec<crate::recipes::RecipeInstance>) {
        self.recipes.load(list);
    }

    // ---- What is to be written ----

    /// The instances as `recipes.json` is written, chunk by chunk, if they changed since they
    /// were last taken; the flag is cleared.
    pub fn take_recipes_cursor(&mut self) -> Option<ListCursor> {
        if !self.recipes_changed {
            return None;
        }
        self.recipes_changed = false;
        Some(ListCursor::saved_recipes(self))
    }

    /// True when an instance's state or log changed since `recipe-state.json` was last taken
    /// (spec 066). It is not a definition: the saver writes it on its own, slower, schedule.
    pub fn recipe_state_unsaved(&self) -> bool {
        self.recipes.kept_unsaved()
    }

    /// `recipe-state.json` as a cursor, and what is unsaved cleared; `None` when nothing changed.
    pub fn take_recipe_state_cursor(&mut self) -> Option<ListCursor> {
        if !self.recipes.kept_unsaved() {
            return None;
        }
        self.recipes.fit_kept();
        self.recipes.take_kept();
        Some(ListCursor::saved_recipe_state(self))
    }

    pub fn mark_recipe_state_unsaved(&mut self) {
        self.recipes.mark_kept();
    }

    /// The state and logs read from `recipe-state.json`, before the instances start. The number
    /// of instances restored.
    pub fn restore_recipe_state(&mut self, text: &str) -> usize {
        self.recipes.restore_kept(text)
    }

    pub fn mark_recipes_changed(&mut self) {
        self.recipes_changed = true;
    }

    pub fn recipes_changed(&self) -> bool {
        self.recipes_changed
    }
}
