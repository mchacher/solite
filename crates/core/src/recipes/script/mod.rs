//! Script recipes (spec 041): recipes written in JavaScript, in Sowel's script-recipe format, run
//! by QuickJS through `rquickjs`: one runtime for the engine (spec 058) and one context per
//! recipe, shared by its instances. The loader reads a source text, the shim (`shim.js`) implements the script API in
//! the recipe's own context, `ScriptRecipe` is one more implementation of the SDK's `Recipe`
//! trait (the engine serves it like a built-in recipe), `slots` is the host's validation of an
//! instance's settings, and `limits` holds the bounds: memory, time, stack, collector.
//!
//! The core never touches hardware: the runtimes come from the `ScriptRuntimes` adapter (the
//! host's default is `SystemRuntimes`, the firmware gives its own allocator), and the time limits
//! read the monotonic clock the engine is given.

mod book;
mod files;
mod limits;
mod load;
mod runtime;
mod shared;
mod slots;
pub mod steps;
mod swap;

use std::sync::Arc;

pub(crate) use files::SharedTrust;
pub use files::{ScriptFiles, StorageFiles};
pub use limits::{
    HeldCounter, MAX_ALIAS_BYTES, MAX_BOOK_STEP, MAX_INFO_BYTES, MAX_LOG_LINES_PER_CALL,
    MAX_SCRIPT_BYTES, MAX_TIMERS, NewRuntime, RUNTIME_STACK_BYTES, Reason, RefusedFlag,
    SCRIPT_ADMISSION_ROOM, SCRIPT_CALL_LIMIT_MS, SCRIPT_LOAD_LIMIT_MS, SCRIPT_MEMORY_LIMIT,
    SCRIPT_STACK_BYTES, SHARED_MEMORY_LIMIT, SYSTEM_MEMORY_LIMIT, SYSTEM_SHARED_LIMIT,
    ScriptRuntimes, SystemRuntimes,
};
#[doc(hidden)]
pub use load::study_install;
pub use load::{MAX_INSTALLED_ID_CHARS, RESERVED_IDS, ScriptSummary};
pub use runtime::ScriptRecipe;
pub use shared::{OWNER_SLOTS, Owners, SharedRuntime};
pub use slots::{MAX_SLOT_EQUIPMENTS, SlotDef, SlotKind};
pub use swap::{Replaced, UpdateFailure};

use super::runners::RecipeRunners;
use super::{RecipeEngine, ScriptClock, ScriptOrigin, ScriptSource};
use load::Rules;

impl RecipeEngine {
    /// Where the installed scripts' files are read again (a rebuild, an update's rollback).
    pub fn set_script_files(&mut self, files: Arc<dyn ScriptFiles>) {
        self.script_trust
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .files = Some(files);
    }

    /// The recipe key that checks a file read again (the home's, as the boot load uses it).
    pub fn set_script_key(&mut self, key: Option<ed25519_dalek::VerifyingKey>) {
        self.script_trust
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .key = key;
    }

    /// The runtime's total and limit, when there is one, as the task last published them
    /// (`GET /system/resources`, the install's admission rule).
    pub fn script_runtime_figures(&self) -> Option<(usize, usize)> {
        self.figures().runtime
    }

    /// What the empty context kept first in the engine's runtime takes, in bytes, as published.
    pub fn script_anchor_bytes(&self) -> Option<usize> {
        self.figures().anchor
    }
}

/// A script recipe the runners made, not yet known to the engine: the recipe, what the host
/// prints of it, how to make it again, and what the engine keeps of where it came from.
pub(crate) struct MadeScript {
    recipe: ScriptRecipe,
    summary: ScriptSummary,
    rebuild: super::Rebuild,
    kept: ScriptOrigin,
}

impl MadeScript {
    /// The engine takes the recipe's description and the runners the recipe, at the same index.
    pub(crate) fn register(
        self,
        engine: &mut RecipeEngine,
        runners: &mut RecipeRunners,
    ) -> Result<ScriptSummary, String> {
        let invalid = |reason: String| format!("Script recipe invalid: {reason}");
        engine.add_script(self.kept).map_err(invalid)?;
        runners.push(Box::new(self.recipe), Some(self.rebuild));
        Ok(self.summary)
    }
}

impl RecipeRunners {
    /// The one runtime (spec 058), made at the first script: every script recipe has a context of
    /// its own in it.
    pub(crate) fn shared_runtime(
        &mut self,
        runtimes: &Arc<dyn ScriptRuntimes>,
        clock: &ScriptClock,
    ) -> Result<Arc<SharedRuntime>, String> {
        if let Some(shared) = &self.shared {
            return Ok(Arc::clone(shared));
        }
        let shared = SharedRuntime::new(runtimes.as_ref(), clock)
            .map_err(|e| format!("Script recipe invalid: {e}"))?;
        self.shared = Some(Arc::clone(&shared));
        Ok(shared)
    }

    /// What the runtime holds beyond its own base, the books apart, the empty context's bytes, and
    /// the books charged in all (spec 098, the QEMU phase's line after every recipe was unloaded):
    /// `(blocks beyond the base, anchor, books)`. Nothing is held beyond the anchor once every
    /// recipe is gone, and no book.
    pub fn script_after_unload(&self) -> Option<(usize, usize, usize)> {
        self.shared
            .as_ref()
            .map(|s| (s.beyond_base(), s.anchor_bytes(), s.books_total()))
    }

    /// QuickJS's own accounting of the runtime (the measures').
    pub fn script_runtime_usage(&self) -> Option<rquickjs::qjs::JSMemoryUsage> {
        self.shared.as_ref().map(|s| s.memory_usage())
    }

    /// What the empty context kept first in the runtime takes, in bytes.
    pub fn script_anchor_bytes(&self) -> Option<usize> {
        self.shared.as_ref().map(|s| s.anchor_bytes())
    }

    /// The runtime's total and limit, when there is one.
    pub fn script_runtime_figures(&self) -> Option<(usize, usize)> {
        self.shared.as_ref().map(|s| (s.total_held(), s.limit()))
    }

    /// Makes a script recipe from its source (spec 041, R1, R3.8): a context in the runtime, the
    /// script run once, its definition checked. No lock is needed: nothing of the home is read. The
    /// error is `Script recipe invalid: <reason>`. `clock` is the monotonic clock, in
    /// milliseconds, of the time limits.
    pub(crate) fn make_script(
        &mut self,
        source: &str,
        runtimes: Arc<dyn ScriptRuntimes>,
        clock: ScriptClock,
        origin: ScriptSource,
    ) -> Result<MadeScript, String> {
        let invalid = |reason: String| format!("Script recipe invalid: {reason}");
        let rules = rules_of(origin);
        let shared = self.shared_runtime(&runtimes, &clock).map_err(invalid)?;
        self.clock = Some(Arc::clone(&clock));
        let (recipe, summary) = load::load(source, &shared, rules).map_err(invalid)?;
        if let ScriptSource::Installed { version } = origin
            && summary
                .version
                .as_deref()
                .and_then(crate::update::Version::parse)
                != Some(version)
        {
            return Err("version differs from the signed one".to_string());
        }
        let limit = runtimes.share_limit();
        // An installed script's source is not kept: a rebuild reads its file again (spec 058).
        let rebuild = match origin {
            ScriptSource::BuiltIn => rebuild_of(&Arc::from(source), &shared, rules),
            ScriptSource::Installed { .. } => {
                let version =
                    crate::update::Version::parse(summary.version.as_deref().unwrap_or(""))
                        .ok_or_else(|| invalid("version must be x.y.z".to_string()))?;
                rebuild_installed(&summary.id, version, &self.trust, &shared)
            }
        };
        let kept = ScriptOrigin {
            source: origin,
            info: recipe.info_arc(),
            limit,
            declared: summary.version.clone(),
        };
        Ok(MadeScript {
            recipe,
            summary,
            rebuild,
            kept,
        })
    }

    /// Loads a script recipe and registers it with an engine that no thread shares (the boot's load,
    /// the tests): made, then known to both sides.
    pub fn load_script_as(
        &mut self,
        engine: &mut RecipeEngine,
        source: &str,
        runtimes: Arc<dyn ScriptRuntimes>,
        clock: ScriptClock,
        origin: ScriptSource,
    ) -> Result<ScriptSummary, String> {
        let made = self.make_script(source, runtimes, clock, origin)?;
        let summary = made.register(engine, self)?;
        self.publish();
        Ok(summary)
    }

    /// The same for a script given by `--recipe-script` (the built-in rules).
    pub fn load_script(
        &mut self,
        engine: &mut RecipeEngine,
        source: &str,
        runtimes: Arc<dyn ScriptRuntimes>,
        clock: ScriptClock,
    ) -> Result<ScriptSummary, String> {
        self.load_script_as(engine, source, runtimes, clock, ScriptSource::BuiltIn)
    }

    /// Takes a script out (an engine no thread shares): its instances stop and stay, its context
    /// goes. False when no script has that id.
    pub fn unload_script(
        &mut self,
        engine: &mut RecipeEngine,
        id: &str,
        wall: u64,
        log: bool,
    ) -> bool {
        let removed = engine.remove_script(id, wall, log);
        self.run_cmds(engine.take_cmds());
        removed
    }
}

/// The rules a script of this origin is held to.
pub(crate) fn rules_of(origin: ScriptSource) -> Rules {
    match origin {
        ScriptSource::BuiltIn => Rules::BUILT_IN,
        ScriptSource::Installed { .. } => Rules::INSTALLED,
    }
}

/// How the context of an installed script is made again after a failure: its signed file is read
/// again and checked as at the boot load (signature, and the version that was loaded), and its
/// source dropped after the load.
pub(crate) fn rebuild_installed(
    id: &str,
    version: crate::update::Version,
    trust: &SharedTrust,
    shared: &Arc<SharedRuntime>,
) -> super::Rebuild {
    let (id, shared, trust) = (id.to_string(), Arc::clone(shared), Arc::clone(trust));
    Box::new(move || {
        let source = files::installed_source(&trust, &id, version)?;
        load::load(&source, &shared, Rules::INSTALLED)
            .map(|(recipe, _)| Box::new(recipe) as Box<dyn solite_recipe_sdk::Recipe + Send>)
    })
}

/// How the context is made again after a failure: from the same source, under the same rules.
pub(crate) fn rebuild_of(
    text: &Arc<str>,
    shared: &Arc<SharedRuntime>,
    rules: Rules,
) -> super::Rebuild {
    let (text, shared) = (Arc::clone(text), Arc::clone(shared));
    Box::new(move || {
        load::load(&text, &shared, rules)
            .map(|(recipe, _)| Box::new(recipe) as Box<dyn solite_recipe_sdk::Recipe + Send>)
    })
}
