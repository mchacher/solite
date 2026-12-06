//! The home's part of the release check and pull (spec 039): the tickets, taken under the lock.

use std::sync::{Arc, Mutex};

use super::Home;
use crate::backup::Pacing;
#[cfg(feature = "script-recipes")]
use crate::devices::lock;
use crate::failure::Outcome;
#[cfg(feature = "script-recipes")]
use crate::recipes::install::{NOT_CONFIGURED, read_catalogue};
use crate::settings;
use crate::update::UpdateStatus;
use crate::update::release::{DEFAULT_MANIFEST_URL, Fetcher, Limits, ReleaseTicket, Releases};

impl Home {
    /// The releases state, shared with the tickets (`GET /system/version` reads its cache).
    pub fn releases(&self) -> Arc<Releases> {
        Arc::clone(&self.releases)
    }

    /// The program's updates share their status with the home (spec 043), so the restart route
    /// knows of an installation and of a probation.
    pub fn set_update_status(&mut self, status: Arc<UpdateStatus>) {
        status.events().set_live(self.live());
        self.update_status = status;
    }

    /// Why a restart now is refused, as the 409's text (spec 043, R1.2): an update received or
    /// installed, an update check, a backup, or the running image on probation. `None`: an update
    /// or a restore that waits for its restart does not refuse, the box restarts anyway.
    pub fn restart_refusal(&self) -> Option<&'static str> {
        self.update_status
            .restart_refusal()
            .or_else(|| self.releases.busy_message())
            .or_else(|| {
                (self.backup_state().phase() != crate::backup::Phase::Idle
                    && !self.backup_state().is_pending())
                .then_some("Backup already in progress")
            })
    }

    /// The manifest's address: the setting, or the default when unset or empty.
    fn manifest_url(&self) -> String {
        self.settings
            .get(settings::MANIFEST_URL)
            .filter(|url| !url.is_empty())
            .unwrap_or(DEFAULT_MANIFEST_URL)
            .to_string()
    }

    /// The right to check (`check`) or pull (not): 503 while the clock is not set, 409 while a
    /// check or a pull runs. `now` is the wall clock.
    pub fn release_ticket(&self, check: bool, now: u64) -> Outcome<ReleaseTicket> {
        let url = self.manifest_url();
        if check {
            self.releases.begin_check(&url, now)
        } else {
            self.releases.begin_pull(&url, now)
        }
    }

    /// The automatic check (R6, spec 104): `Some` when the setting `update.autoCheck` is on (unless
    /// it is `"false"`) and the check is due (`mono_ms`, the monotonic clock), the clock set and
    /// nothing running. The check reads the recipe catalogue after the manifest when the build has
    /// a recipe key.
    pub fn auto_check_ticket(&self, wall_ms: u64, mono_ms: u64) -> Option<AutoCheck> {
        let enabled = self.settings.get(settings::AUTO_CHECK) != Some("false");
        let ticket = self
            .releases
            .auto_ticket(enabled, &self.manifest_url(), wall_ms, mono_ms)?;
        Some(AutoCheck {
            ticket,
            #[cfg(feature = "script-recipes")]
            catalogue: self
                .install
                .installs
                .key()
                .is_some()
                .then(|| CatalogueRead {
                    url: self.catalogue_url(),
                    wall: wall_ms,
                    installs: self.install.installs.clone(),
                }),
        })
    }

    /// The automatic check's job could not start: ask again in a minute (R6).
    pub fn auto_check_postpone(&self, mono_ms: u64) {
        self.releases.postpone_auto(mono_ms);
    }

    /// The automatic check runs on a thread started for it (no `recipe` thread on the box): the
    /// next one a day later (D133).
    pub fn auto_check_defer_day(&self, mono_ms: u64) {
        self.releases.defer_auto_day(mono_ms);
    }
}

/// What the automatic check reads of the catalogue (spec 104), fixed when the ticket is taken.
#[cfg(feature = "script-recipes")]
#[derive(Debug)]
struct CatalogueRead {
    url: String,
    wall: u64,
    installs: crate::recipes::install::RecipeInstalls,
}

/// The automatic check's right to run (spec 104): the release ticket, held from the manifest to the
/// end of the catalogue, so the one-job mark covers both reads. Dropping it ends the job.
#[derive(Debug)]
pub struct AutoCheck {
    ticket: ReleaseTicket,
    /// `Some` when the build has a recipe key.
    #[cfg(feature = "script-recipes")]
    catalogue: Option<CatalogueRead>,
}

impl AutoCheck {
    /// Runs the check: the manifest (fills the cache, never installs), then the recipe catalogue
    /// whether or not the manifest read succeeded. The home's lock is held only for the memory
    /// check and to keep the catalogue, never while a read waits on the network. The catalogue read
    /// does not count for the refresh's pace.
    pub fn run(
        self,
        home: &Mutex<Home>,
        fetcher: &mut dyn Fetcher,
        pacing: &mut dyn Pacing,
        limits: Limits,
    ) {
        self.ticket.check_auto(fetcher, pacing, limits);
        #[cfg(feature = "script-recipes")]
        match &self.catalogue {
            None => log::info!("recipes: catalogue not read: {}", NOT_CONFIGURED),
            Some(read) => {
                let refusal = lock(home).internal_refusal(true);
                if let Some(refusal) = refusal {
                    log::info!("recipes: catalogue not read: {}", refusal.message);
                } else {
                    // A failed read is logged and kept by `read_catalogue`.
                    let _ = read_catalogue(
                        home,
                        &read.url,
                        read.wall,
                        fetcher,
                        pacing,
                        limits,
                        &**read.installs.probe(),
                    );
                }
            }
        }
        #[cfg(not(feature = "script-recipes"))]
        let _ = home;
    }
}
