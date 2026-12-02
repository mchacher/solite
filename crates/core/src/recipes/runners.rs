//! `RecipeRunners` (spec 099, R2): what runs the recipes, owned by the recipes task and never by
//! the home: the SDK's `Recipe` objects (a script recipe's QuickJS context), the one runtime they
//! share, the script files' trust and the clock of the time limits. Nothing else holds a QuickJS
//! object once the boot has handed the runners to the task, so no lock is needed to call one.
//! The engine side (`RecipeEngine`) knows each recipe by its index here: the two lists grow and
//! shrink together, the engine's operations leaving `RunnerCmd`s for the task to run on this side.
//! What the runners publish for the engine side to read (`Figures`) is written after each unit.

use std::sync::Arc;

use solite_recipe_sdk::Recipe;

use super::{Figures, Rebuild, RecipeEngine, RunnerCmd, ScriptClock, SharedFigures};

/// One recipe on the runners' side.
pub(crate) struct RunnerSlot {
    /// `None` while a script recipe is failed (its runtime is dropped).
    pub recipe: Option<Box<dyn Recipe + Send>>,
    /// How a script recipe's runtime is made again after a failure.
    pub rebuild: Option<Rebuild>,
}

/// The recipes' runners, at most `MAX_SCRIPT_RECIPES` scripts (and the tests' own recipes).
pub struct RecipeRunners {
    pub(crate) slots: Vec<RunnerSlot>,
    /// The one QuickJS runtime of every script recipe (spec 058), made at the first script.
    #[cfg(feature = "script-recipes")]
    pub(crate) shared: Option<Arc<super::script::SharedRuntime>>,
    /// Where an installed script's file is read again (spec 058): its source is not kept in RAM.
    #[cfg(feature = "script-recipes")]
    pub(crate) trust: super::script::SharedTrust,
    /// The clock of the scripts' time limits and of the task's bursts, given with the first script
    /// loaded.
    pub(crate) clock: Option<ScriptClock>,
    figures: SharedFigures,
}

impl RecipeRunners {
    /// The runners of an engine: they share its script trust (the key and the files, which the
    /// home sets) and publish their figures to it.
    pub fn for_engine(engine: &RecipeEngine) -> RecipeRunners {
        RecipeRunners {
            slots: Vec::new(),
            #[cfg(feature = "script-recipes")]
            shared: None,
            #[cfg(feature = "script-recipes")]
            trust: engine.script_trust_cell(),
            clock: None,
            figures: engine.figures_cell(),
        }
    }

    /// The clock the runners' time limits read, once a script gave it.
    pub fn clock(&self) -> Option<&ScriptClock> {
        self.clock.as_ref()
    }

    /// Puts a recipe on this side, at the index the engine gave it.
    pub(crate) fn push(&mut self, recipe: Box<dyn Recipe + Send>, rebuild: Option<Rebuild>) {
        self.slots.push(RunnerSlot {
            recipe: Some(recipe),
            rebuild,
        });
    }

    /// How many recipes this side holds (the engine's `natives` has as many).
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Runs what the engine side left to do, in order: a recipe forgets an instance, drops its
    /// runtime, or goes with its place.
    pub(crate) fn run_cmds(&mut self, cmds: Vec<RunnerCmd>) {
        for cmd in cmds {
            match cmd {
                RunnerCmd::Stop { provider, handle } => {
                    if let Some(recipe) = self
                        .slots
                        .get_mut(provider)
                        .and_then(|slot| slot.recipe.as_mut())
                    {
                        recipe.stop(handle);
                    }
                }
                RunnerCmd::Drop { provider } => {
                    if let Some(slot) = self.slots.get_mut(provider) {
                        slot.recipe = None;
                    }
                }
                RunnerCmd::Remove { provider } => {
                    if provider < self.slots.len() {
                        self.slots.remove(provider);
                    }
                }
            }
        }
        self.publish();
    }

    /// Makes a failed script recipe's runtime again (its load: up to the load limit). The reason
    /// when it cannot.
    pub(crate) fn rebuild(&mut self, provider: usize) -> Result<(), String> {
        let Some(slot) = self.slots.get_mut(provider) else {
            return Ok(());
        };
        let Some(rebuild) = slot.rebuild.as_mut() else {
            return Err("no way to make the recipe again".to_string());
        };
        let recipe = rebuild()?;
        slot.recipe = Some(recipe);
        self.publish();
        Ok(())
    }

    /// Publishes the counters of each recipe that runs and the runtime's totals, for the engine
    /// side to read without waiting for a call (`GET /system/resources`, the box's `scripts:`
    /// line, the install's admission).
    pub fn publish(&self) {
        let scripts = self
            .slots
            .iter()
            .map(|slot| {
                slot.recipe
                    .as_ref()
                    .and_then(|recipe| recipe.run_stats())
                    .unwrap_or_default()
            })
            .collect();
        #[cfg(feature = "script-recipes")]
        let (runtime, anchor) = match &self.shared {
            Some(shared) => (
                Some((shared.total_held(), shared.limit())),
                Some(shared.anchor_bytes()),
            ),
            None => (None, None),
        };
        #[cfg(not(feature = "script-recipes"))]
        let (runtime, anchor) = (None, None);
        let mut cell = self
            .figures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *cell = Figures {
            scripts,
            runtime,
            anchor,
        };
    }
}
