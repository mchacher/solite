//! The modes' impacts on the home (spec 071): Sowel's `setZoneImpact`, `removeZoneImpact`,
//! `executeImpact` and `applyModeToZone` (`src/modes/mode-manager.ts`). The impacts live in
//! `mode-impacts.json` and are never held between requests (the worst case has no room): each
//! method reads the file through the storage it is given (`read_capped`, size first, as
//! `script_install.rs` reads an installed recipe), does its work and drops what it read. The
//! core still does no I/O of its own: the storage is the caller's, as for `load_installed_scripts`.

use std::fmt;
use std::sync::Arc;

use serde_json::{Map, Value};

use super::{Home, new_id};
use crate::devices::{Id, Random};
use crate::engine::{MODE_IMPACTS_FILE, Storage};
use crate::failure::{Failure, Outcome};
use crate::modes::impacts::{self, Action, Kind, ZoneModeImpact};
use crate::modes::{MAX_IMPACTS_FILE_BYTES, Mode};
use crate::orders::prepare;
use crate::recipes::units::{InternalWrite, ModeRun};

/// The storage the impacts are read from and written to: the program's, shared with the engine
/// (a file system takes no `&mut`). Behind a handle so that `Home` stays `Debug`.
#[derive(Clone)]
pub struct ImpactFiles(Arc<dyn Storage + Send + Sync>);

impl ImpactFiles {
    pub fn new(storage: Arc<dyn Storage + Send + Sync>) -> Self {
        ImpactFiles(storage)
    }
}

impl fmt::Debug for ImpactFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ImpactFiles")
    }
}

fn mode_not_found(id: &str) -> Failure {
    Failure::new(404, format!("Mode not found: {id}"))
}

fn zone_not_found() -> Failure {
    Failure::new(404, "Zone not found")
}

impl Home {
    /// Where the impacts are kept; the program gives it once, at start.
    pub fn set_impact_storage(&mut self, storage: Arc<dyn Storage + Send + Sync>) {
        self.impact_files = Some(ImpactFiles::new(storage));
    }

    /// The storage of the impacts, for the routes (they hand it to the methods below).
    pub fn impact_storage(&self) -> Option<Arc<dyn Storage + Send + Sync>> {
        self.impact_files.as_ref().map(|files| Arc::clone(&files.0))
    }

    /// The impacts in the file; none when it is missing, over its cap or does not parse (logged
    /// once). An impact whose mode or zone no longer exists (a deletion that could not write the
    /// file, a backup was reading it) is left out: it never counts toward the caps and the next
    /// write drops it. A storage that cannot be read is the error.
    fn read_impacts(&self, storage: &dyn Storage) -> Result<Vec<ZoneModeImpact>, String> {
        let mut list = self.read_file_impacts(storage)?;
        list.retain(|i| {
            self.modes.get(&i.mode_id).is_some() && self.zones.get(&i.zone_id).is_some()
        });
        Ok(list)
    }

    fn read_file_impacts(&self, storage: &dyn Storage) -> Result<Vec<ZoneModeImpact>, String> {
        let text = storage.read_capped(MODE_IMPACTS_FILE, MAX_IMPACTS_FILE_BYTES)?;
        let Some(text) = text else {
            return Ok(Vec::new());
        };
        match impacts::parse_file(&text) {
            Ok(list) => Ok(list),
            Err(reason) => {
                if !self.impacts_warned.replace(true) {
                    log::warn!(
                        "modes: no impact, {} is not valid: {reason}",
                        storage.locate(MODE_IMPACTS_FILE)
                    );
                }
                Ok(Vec::new())
            }
        }
    }

    /// The same for a route that answers: a storage that cannot be read gives no impact, logged.
    fn impacts_or_none(&self, storage: &dyn Storage) -> Vec<ZoneModeImpact> {
        self.read_impacts(storage).unwrap_or_else(|reason| {
            log::warn!("modes: no impact, the file cannot be read: {reason}");
            Vec::new()
        })
    }

    /// Every impact, read for one answer (`GET /modes`).
    pub fn all_mode_impacts(&self, storage: &dyn Storage) -> Vec<ZoneModeImpact> {
        self.impacts_or_none(storage)
    }

    /// The impacts of a mode, read for one answer (`GET /modes/:id`).
    pub fn impacts_of_mode(&self, storage: &dyn Storage, mode: &Id) -> Vec<ZoneModeImpact> {
        let mut list = self.impacts_or_none(storage);
        list.retain(|i| i.mode_id == *mode);
        list
    }

    /// `GET /zones/:zoneId/mode-impacts`: the zone's impacts; 404 for an unknown zone.
    pub fn zone_mode_impacts(
        &self,
        storage: &dyn Storage,
        zone: &str,
    ) -> Outcome<Vec<ZoneModeImpact>> {
        let zone = self
            .zones
            .find(zone)
            .map(|z| z.id)
            .ok_or_else(zone_not_found)?;
        let mut list = self.impacts_or_none(storage);
        list.retain(|i| i.zone_id == zone);
        Ok(list)
    }

    /// Writes the file from `list`, in chunks of one impact. A backup that reads the files, or a
    /// restore that waits for the restart, refuses it (409); a failure is 500 and the file is as
    /// it was (the storage replaces a file whole or not at all).
    fn write_impacts(&self, storage: &dyn Storage, list: &[ZoneModeImpact]) -> Outcome<()> {
        let state = self.backup_state();
        if state.is_pending() {
            return Err(Failure::new(409, "A restore waits for the restart"));
        }
        let Some(_writing) = state.try_write() else {
            return Err(Failure::new(409, "A backup is running, try again"));
        };
        storage
            .write(MODE_IMPACTS_FILE, &mut impacts::chunks(list))
            .map_err(|reason| {
                log::error!("modes: {reason}");
                Failure::new(500, "Cannot save the mode impacts")
            })?;
        self.impacts_warned.set(false);
        Ok(())
    }

    /// The factory reset: the file is deleted, not rewritten. A failure (a backup is reading the
    /// files) is logged: the impacts left name no mode and no zone, so they are never read.
    pub(super) fn remove_impacts_file(&self) {
        let Some(files) = &self.impact_files else {
            return;
        };
        let state = self.backup_state();
        let Some(_writing) = state.try_write().filter(|_| !state.is_pending()) else {
            log::warn!("modes: impacts file not deleted, a backup or a restore is on");
            return;
        };
        if let Err(reason) = files.0.remove(MODE_IMPACTS_FILE) {
            log::warn!("modes: impacts file not deleted: {reason}");
        }
        self.impacts_warned.set(false);
    }

    /// `PUT /modes/:id/impacts/:zoneId`: Sowel's upsert, the pair's id kept on a replace.
    pub fn set_mode_impact(
        &mut self,
        storage: &dyn Storage,
        mode: &str,
        zone: &str,
        actions: Vec<Action>,
        random: Random,
    ) -> Outcome<ZoneModeImpact> {
        let mode = self
            .modes
            .find(mode)
            .map(|m| m.id)
            .ok_or_else(|| mode_not_found(mode))?;
        let zone = self
            .zones
            .find(zone)
            .map(|z| z.id)
            .ok_or_else(zone_not_found)?;
        let mut list = self.read_impacts(storage).map_err(|reason| {
            log::error!("modes: the impacts cannot be read: {reason}");
            Failure::new(500, "Cannot read the mode impacts")
        })?;
        let impact = impacts::upsert(&mut list, mode, zone, &actions, || new_id(random))?;
        self.write_impacts(storage, &list)?;
        Ok(impact)
    }

    /// `DELETE /modes/:id/impacts/:zoneId`: 404 when the pair has none.
    pub fn remove_mode_impact(
        &mut self,
        storage: &dyn Storage,
        mode: &str,
        zone: &str,
    ) -> Outcome<()> {
        let none = || Failure::new(404, "Impact not found");
        let mode = Id::parse(mode).ok_or_else(none)?;
        let zone = Id::parse(zone).ok_or_else(none)?;
        let mut list = self.read_impacts(storage).map_err(|reason| {
            log::error!("modes: the impacts cannot be read: {reason}");
            Failure::new(500, "Cannot read the mode impacts")
        })?;
        let before = list.len();
        list.retain(|i| !(i.mode_id == mode && i.zone_id == zone));
        if list.len() == before {
            return Err(none());
        }
        self.write_impacts(storage, &list)
    }

    /// Removes the impacts `gone` names (a mode or a zone deleted, the factory reset); nothing is
    /// written when none matches. A failure is logged: the deletion it follows is not undone.
    pub(super) fn drop_impacts(&self, gone: impl Fn(&ZoneModeImpact) -> bool) {
        let Some(files) = &self.impact_files else {
            return;
        };
        let storage: &dyn Storage = &*files.0;
        let mut list = match self.read_file_impacts(storage) {
            Ok(list) => list,
            Err(reason) => {
                log::warn!("modes: the impacts cannot be read to drop some: {reason}");
                return;
            }
        };
        let before = list.len();
        list.retain(|i| {
            !gone(i) && self.modes.get(&i.mode_id).is_some() && self.zones.get(&i.zone_id).is_some()
        });
        if list.len() != before
            && let Err(e) = self.write_impacts(storage, &list)
        {
            log::warn!("modes: impacts not dropped: {}", e.message);
        }
    }

    /// `POST /modes/:id/apply-to-zone/:zoneId`: runs the pair's impact now; 404 when none.
    pub fn apply_mode_to_zone(
        &mut self,
        storage: &dyn Storage,
        mode: &str,
        zone: &str,
        now: u64,
    ) -> Outcome<()> {
        let found = self
            .modes
            .find(mode)
            .cloned()
            .ok_or_else(|| mode_not_found(mode))?;
        let none = || {
            Failure::new(
                404,
                format!("No impacts configured for mode {mode} on zone {zone}"),
            )
        };
        let zone = Id::parse(zone).ok_or_else(none)?;
        let list = self.impacts_or_none(storage);
        let impact = list
            .iter()
            .find(|i| i.mode_id == found.id && i.zone_id == zone)
            .ok_or_else(none)?;
        let deferred = self.run_impact(impact, &found.name, now);
        if deferred
            && !self.recipes.request_mode_run(ModeRun {
                mode: found.id,
                zone: Some(zone),
            })
        {
            return Err(Failure::new(503, "Recipes busy"));
        }
        log::info!("mode {} applied to a zone", found.name);
        Ok(())
    }

    /// Runs the impacts of a mode that just turned on, and gives how many (the log line's
    /// `impactCount`). Nothing when no storage was given.
    pub(super) fn run_mode_impacts(&mut self, mode: &Mode, now: u64) -> usize {
        let Some(files) = self.impact_files.clone() else {
            return 0;
        };
        let mut list = self.impacts_or_none(&*files.0);
        list.retain(|i| i.mode_id == mode.id);
        let mut deferred = false;
        for impact in &list {
            deferred |= self.run_impact(impact, &mode.name, now);
        }
        // The recipe actions run on the recipes' task, a moment later (spec 099).
        if deferred
            && !self.recipes.request_mode_run(ModeRun {
                mode: mode.id,
                zone: None,
            })
        {
            log::warn!(
                "mode {}: the recipes' actions were not run, the task has too many waiting",
                mode.name
            );
        }
        list.len()
    }

    /// Sowel's `executeImpact`: each action in order; one that cannot run is logged and the
    /// others still run. The recipe actions are not run here (they call recipes, which run on the
    /// task, spec 099): `true` when the impact has some.
    fn run_impact(&mut self, impact: &ZoneModeImpact, mode_name: &str, now: u64) -> bool {
        let actions = match impact.parsed_actions() {
            Ok(actions) => actions,
            Err(reason) => {
                log::warn!(
                    "mode {mode_name}: an impact was skipped, its actions are not valid: {reason}"
                );
                return false;
            }
        };
        let mut deferred = false;
        for action in &actions {
            if action.kind != Kind::Order {
                deferred = true;
                continue;
            }
            if let Err(e) = self.run_action(action, now) {
                log::warn!(
                    "mode {mode_name}: an action was skipped: {} ({})",
                    e.message,
                    e.status
                );
            }
        }
        deferred
    }

    /// What the recipes' task asks of the instances for a mode run waiting: the impacts of the
    /// mode (or of the one zone) read again, their recipe actions merged per instance in the order
    /// of the actions (the last toggle wins, the params merge key by key). An action that cannot
    /// run is logged and the others run.
    pub(crate) fn mode_recipe_writes(&mut self, run: ModeRun, _now: u64) -> Vec<InternalWrite> {
        let Some(files) = self.impact_files.clone() else {
            return Vec::new();
        };
        let name = self
            .modes
            .list()
            .iter()
            .find(|m| m.id == run.mode)
            .map_or_else(|| "?".to_string(), |m| m.name.clone());
        let mut list = self.impacts_or_none(&*files.0);
        list.retain(|i| i.mode_id == run.mode && run.zone.is_none_or(|z| z == i.zone_id));
        let mut writes: Vec<InternalWrite> = Vec::new();
        for impact in &list {
            let Ok(actions) = impact.parsed_actions() else {
                continue;
            };
            for action in actions.iter().filter(|a| a.kind != Kind::Order) {
                if let Err(e) = self.merge_recipe_action(action, &mut writes) {
                    log::warn!(
                        "mode {name}: an action was skipped: {} ({})",
                        e.message,
                        e.status
                    );
                }
            }
        }
        writes
    }

    /// One recipe action, validated as the routes of the instance do and merged into `writes`.
    fn merge_recipe_action(&self, action: &Action, writes: &mut Vec<InternalWrite>) -> Outcome<()> {
        let instance = action.instance_id.as_deref().unwrap_or("");
        let id = Id::parse(instance)
            .filter(|id| self.recipes.get(id).is_some())
            .ok_or_else(|| Failure::new(404, "Recipe instance not found"))?;
        let at = match writes.iter().position(|w| w.id == id) {
            Some(at) => at,
            None => {
                writes.push(InternalWrite {
                    id,
                    enabled: None,
                    params: None,
                });
                writes.len() - 1
            }
        };
        let write = &mut writes[at];
        match action.kind {
            Kind::RecipeToggle => write.enabled = Some(action.enabled.unwrap_or(false)),
            _ => {
                let mut given: Map<String, Value> = Map::new();
                if let Some(raw) = &action.params
                    && let Ok(Value::Object(part)) = serde_json::from_str(raw.get())
                {
                    given = part;
                }
                let given = Value::Object(given);
                crate::recipes::params_text(&given)
                    .ok_or_else(|| Failure::new(400, "Invalid params: params too large"))?;
                crate::recipes::check_depth(&given)?;
                if let Value::Object(given) = given {
                    write.params.get_or_insert_with(Map::new).extend(given);
                }
            }
        }
        Ok(())
    }

    /// Sowel's `executeAction`. An order goes the way `POST /equipments/:id/orders/:alias` goes
    /// (validated and resolved, then queued for the radio, nobody waiting); a recipe toggle and
    /// the params as the routes of the instance do.
    fn run_action(&mut self, action: &Action, now: u64) -> Outcome<()> {
        match action.kind {
            Kind::Order => {
                let equipment = action.equipment_id.as_deref().unwrap_or("");
                let alias = action.order_alias.as_deref().unwrap_or("");
                let value = match &action.value {
                    Some(raw) => serde_json::from_str(raw.get()).unwrap_or(Value::Null),
                    None => Value::Null,
                };
                let request = prepare(self, equipment, alias, &value)?;
                let at = self.orders().now().unwrap_or(now);
                self.orders()
                    .push_unattended(request, at)
                    .map_err(|_| Failure::new(503, "Busy"))
            }
            // The recipe actions are the task's (`mode_recipe_writes`).
            Kind::RecipeToggle | Kind::RecipeParams => Ok(()),
        }
    }
}
