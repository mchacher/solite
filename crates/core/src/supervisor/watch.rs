//! The watch of the permanent threads (spec 081): a liveness counter per thread, read once a
//! second by the supervisor's tick. A thread with work waiting whose counter does not move for its
//! limit is stuck; the first one, in the order of `Watched`, is returned with its `Reason`. The
//! check is pure: the firmware builds the `Snapshot`s from its counters and does the restart.
//!
//! Limits are counted in ticks, not in time: a late tick counts once, so a slow supervisor never
//! declares a thread stuck. Fixed memory: five small entries, nothing grows.
//!
//! The firmware's use, each tick of one second:
//!
//! ```ignore
//! let snapshots = [script, recipe, live, workers].map(|(beats, waiting)| Snapshot { beats, waiting });
//! if let Some(stuck) = watch.check(snapshots, health) {
//!     log::warn!("supervisor: {} stuck: no progress for {} s with {} waiting",
//!         stuck.watched.name(), stuck.still_ticks, stuck.waiting);
//!     // then `last_rung_restart(stuck.reason, &detail, &mut || Ok(()))`; the watch is latched.
//! }
//! ```

use super::Reason;
use crate::api::MAX_WORKERS;

/// `Script`'s limit, in ticks: the recipes' task (spec 099), whose units waiting are its work.
pub const SCRIPT_LIMIT: u32 = 300;
/// `Api`'s limit, in ticks: every write of the API but the account's runs on it, a restore
/// included.
pub const API_LIMIT: u32 = 300;
/// `Recipe`'s limit, in ticks: a recipe download may take 600 s.
pub const RECIPE_LIMIT: u32 = 900;
/// `Live`'s limit, in ticks: one turn may take about 40 s.
pub const LIVE_LIMIT: u32 = 120;
/// `Workers`' limit, in ticks: all the slots taken and none finishing.
pub const WORKERS_LIMIT: u32 = 120;
/// The server is stuck after this many consecutive failed health calls.
pub const SERVER_FAILURES: u32 = 4;
/// The server is stuck when no health call has ended for this many ticks.
pub const SERVER_SILENT_LIMIT: u32 = 120;
/// The workers have work waiting only when every slot is taken.
pub const WORKERS_ALL_TAKEN: u32 = MAX_WORKERS as u32;

/// The watched threads, in the order the check reads them: the root causes first (a hung script
/// `api` thread blocks the workers that wait on it, which must read `api-stuck`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watched {
    Script = 0,
    Api = 1,
    Recipe = 2,
    Live = 3,
    Workers = 4,
    Server = 5,
}

impl Watched {
    /// Every thread, in the order of the check.
    pub const ALL: [Watched; 6] = [
        Watched::Script,
        Watched::Api,
        Watched::Recipe,
        Watched::Live,
        Watched::Workers,
        Watched::Server,
    ];

    /// The name of the log and of the test route (`/test/hang/<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Watched::Script => "script",
            Watched::Api => "api",
            Watched::Recipe => "recipe",
            Watched::Live => "live",
            Watched::Workers => "workers",
            Watched::Server => "server",
        }
    }

    /// The thread of a name; `None` for an unknown one.
    pub fn from_name(name: &str) -> Option<Watched> {
        Watched::ALL.into_iter().find(|w| w.name() == name)
    }

    /// The reason of the restart when this thread is stuck.
    pub fn reason(self) -> Reason {
        match self {
            Watched::Script => Reason::ScriptStuck,
            Watched::Api => Reason::ApiStuck,
            Watched::Recipe => Reason::RecipeStuck,
            Watched::Live => Reason::LiveStuck,
            Watched::Workers => Reason::WorkersStuck,
            Watched::Server => Reason::ServerStuck,
        }
    }

    /// The limit in ticks; for `Server`, the ticks without a health call ended.
    pub fn limit(self) -> u32 {
        match self {
            Watched::Script => SCRIPT_LIMIT,
            Watched::Api => API_LIMIT,
            Watched::Recipe => RECIPE_LIMIT,
            Watched::Live => LIVE_LIMIT,
            Watched::Workers => WORKERS_LIMIT,
            Watched::Server => SERVER_SILENT_LIMIT,
        }
    }
}

/// What the firmware reads of one thread at a tick (all but `Server`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Its liveness counter (wraps; compared for equality only).
    pub beats: u32,
    /// The work waiting for it (for `Workers`, the slots taken).
    pub waiting: u32,
}

/// What the firmware read of the health thread at a tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HealthFigures {
    /// A call has succeeded since boot (the server rule is off until then).
    pub succeeded_once: bool,
    /// Consecutive failed calls (0 after a success; a "neither" changes nothing).
    pub failures: u32,
    /// Calls ended since boot, whatever the outcome, "neither" included (wraps).
    pub ended: u32,
}

/// A stuck thread: what to log and the reason to restart for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stuck {
    pub watched: Watched,
    pub reason: Reason,
    /// Ticks (seconds) without progress; for `Server`, ticks without a call ended (0 when it is
    /// the consecutive failures that decided).
    pub still_ticks: u32,
    /// Work waiting at that tick (0 for `Server`).
    pub waiting: u32,
}

/// The check. One per box, kept by the supervisor.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    last_beats: [Option<u32>; 5],
    still: [u32; 5],
    last_ended: Option<u32>,
    silent: u32,
    latched: bool,
}

impl Watch {
    pub fn new() -> Watch {
        Watch::default()
    }

    /// One tick: `snapshots` are the threads `Script`, `Api`, `Recipe`, `Live`, `Workers`, in that order.
    /// Returns the first stuck thread; once one is returned the watch is latched and returns
    /// nothing more (the restart is under way, or a stop asked delays it).
    pub fn check(&mut self, snapshots: [Snapshot; 5], health: HealthFigures) -> Option<Stuck> {
        if self.latched {
            return None;
        }
        let mut found = None;
        for (i, snap) in snapshots.iter().enumerate() {
            let watched = Watched::ALL[i];
            let waits = match watched {
                // The slots fill behind a hung script, api or recipe thread (their limit is
                // longer): while one of them waits and is still, the workers are a symptom, not
                // counted.
                Watched::Workers => {
                    let root_cause = (0..3).any(|r| snapshots[r].waiting > 0 && self.still[r] > 0);
                    snap.waiting == WORKERS_ALL_TAKEN && !root_cause
                }
                _ => snap.waiting > 0,
            };
            if waits && self.last_beats[i] == Some(snap.beats) {
                self.still[i] = self.still[i].saturating_add(1);
            } else {
                self.still[i] = 0;
            }
            self.last_beats[i] = Some(snap.beats);
            if found.is_none() && self.still[i] >= watched.limit() {
                found = Some(Stuck {
                    watched,
                    reason: watched.reason(),
                    still_ticks: self.still[i],
                    waiting: snap.waiting,
                });
            }
        }
        if self.last_ended == Some(health.ended) {
            self.silent = self.silent.saturating_add(1);
        } else {
            self.silent = 0;
        }
        self.last_ended = Some(health.ended);
        if found.is_none()
            && health.succeeded_once
            && (health.failures >= SERVER_FAILURES || self.silent >= SERVER_SILENT_LIMIT)
        {
            found = Some(Stuck {
                watched: Watched::Server,
                reason: Reason::ServerStuck,
                still_ticks: self.silent,
                waiting: 0,
            });
        }
        self.latched = found.is_some();
        found
    }
}
