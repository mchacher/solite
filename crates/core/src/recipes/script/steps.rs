//! The steps of a recipe job that run on the recipes' task (spec 099, R7): the load, the swap, the
//! unload and the start of the instances of an install, an update or an uninstall, as messages.

use std::sync::Arc;

use super::{Replaced, ScriptRuntimes, ScriptSummary};
use crate::failure::{Failure, Outcome};
use crate::recipes::locked_host::HomeAccess;
use crate::recipes::task::RecipeTask;
use crate::recipes::{ScriptClock, ScriptSource};
use crate::update::Version;

/// A step of a recipe job that runs on the task (spec 099, R7): the load, the swap, the unload
/// and the start of the instances of an install, an update or an uninstall. Owned data only: the
/// message crosses to the task's thread, the large content (a script's source, at most 32 KB) in
/// one buffer it names.
pub enum LoadStep {
    /// A script loaded with no file behind it (the QEMU image's phase, the host's flag): its
    /// source, where it comes from.
    Load {
        source: String,
        runtimes: Arc<dyn ScriptRuntimes>,
        clock: ScriptClock,
        origin: ScriptSource,
    },
    /// A script taken out, its instances stopped and kept.
    Unload {
        id: String,
    },
    /// The enabled instances start (the boot's first unit).
    StartAll,
    /// What the runtime holds, read on the task's thread (the QEMU image's measures).
    Measure,
    InstallLoad {
        id: String,
        source: String,
        version: Version,
        runtimes: Arc<dyn ScriptRuntimes>,
        clock: ScriptClock,
    },
    InstallAbort {
        id: String,
        wall: u64,
    },
    InstallCommit {
        id: String,
        wall: u64,
    },
    UpdateSwap {
        id: String,
        source: String,
        version: Version,
        runtimes: Arc<dyn ScriptRuntimes>,
        clock: ScriptClock,
    },
    UpdateAbort {
        id: String,
        replaced: Replaced,
        runtimes: Arc<dyn ScriptRuntimes>,
        clock: ScriptClock,
    },
    UpdateCommit {
        id: String,
        wall: u64,
    },
    Uninstall {
        id: String,
        wall: u64,
    },
}

/// What a `LoadStep` gave back.
pub enum LoadAnswer {
    Script(Result<ScriptSummary, String>),
    /// QuickJS's own count of the runtime `(blocks, bytes)`, and what is left after every recipe
    /// was unloaded `(beyond the base, anchor, books)`, when there is a runtime.
    Measured {
        usage: Option<(i64, i64)>,
        after_unload: Option<(usize, usize, usize)>,
    },
    Removed(bool),
    Loaded(Outcome<ScriptSummary>),
    Replaced(Outcome<Replaced>),
    Restored(Result<(), String>),
    Info(Option<String>),
    Done,
}

impl LoadAnswer {
    /// A script load's answer.
    pub fn script(self) -> Result<ScriptSummary, String> {
        match self {
            LoadAnswer::Script(result) => result,
            _ => Err("Internal error".to_string()),
        }
    }

    /// An unload's answer: whether a script had that id.
    pub fn removed(self) -> bool {
        matches!(self, LoadAnswer::Removed(true))
    }

    /// A load's answer; any other is an internal error.
    pub fn loaded(self) -> Outcome<ScriptSummary> {
        match self {
            LoadAnswer::Loaded(result) => result,
            _ => Err(Failure::new(500, "Internal error")),
        }
    }

    pub fn replaced(self) -> Outcome<Replaced> {
        match self {
            LoadAnswer::Replaced(result) => result,
            _ => Err(Failure::new(500, "Internal error")),
        }
    }

    pub fn restored(self) -> Outcome<Result<(), String>> {
        match self {
            LoadAnswer::Restored(result) => Ok(result),
            _ => Err(Failure::new(500, "Internal error")),
        }
    }

    pub fn info(self) -> Outcome<Option<String>> {
        match self {
            LoadAnswer::Info(info) => Ok(info),
            _ => Err(Failure::new(500, "Internal error")),
        }
    }
}

/// Runs a step of a recipe job on the task: no lock is held while a context is made or dropped.
pub fn run_step<H: HomeAccess>(task: &mut RecipeTask, home: &H, step: LoadStep) -> LoadAnswer {
    let answer = match step {
        LoadStep::Load {
            source,
            runtimes,
            clock,
            origin,
        } => LoadAnswer::Script(task.load_script_as(home, &source, runtimes, clock, origin)),
        LoadStep::Unload { id } => {
            let (wall, _) = task.now();
            LoadAnswer::Removed(task.remove_script(home, &id, wall, false))
        }
        LoadStep::StartAll => {
            task.start_all(home);
            LoadAnswer::Done
        }
        LoadStep::Measure => LoadAnswer::Measured {
            usage: task
                .runners()
                .script_runtime_usage()
                .map(|usage| (usage.malloc_count, usage.malloc_size)),
            after_unload: task.runners().script_after_unload(),
        },
        LoadStep::InstallLoad {
            id,
            source,
            version,
            runtimes,
            clock,
        } => LoadAnswer::Loaded(task.install_load(home, &id, &source, version, &runtimes, &clock)),
        LoadStep::InstallAbort { id, wall } => {
            task.install_abort(home, &id, wall);
            LoadAnswer::Done
        }
        LoadStep::InstallCommit { id, wall } => {
            LoadAnswer::Info(task.install_commit(home, &id, wall))
        }
        LoadStep::UpdateSwap {
            id,
            source,
            version,
            runtimes,
            clock,
        } => LoadAnswer::Replaced(task.update_swap(home, &id, &source, version, &runtimes, &clock)),
        LoadStep::UpdateAbort {
            id,
            replaced,
            runtimes,
            clock,
        } => LoadAnswer::Restored(task.update_abort(home, &id, &replaced, &runtimes, &clock)),
        LoadStep::UpdateCommit { id, wall } => {
            LoadAnswer::Info(task.update_commit(home, &id, wall))
        }
        LoadStep::Uninstall { id, wall } => {
            task.uninstall_step(home, &id, wall);
            LoadAnswer::Done
        }
    };
    task.publish();
    answer
}
