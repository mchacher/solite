//! The dashboard's widgets on the home (spec 075): Sowel's `src/api/routes/dashboard.ts`. The
//! widgets live in `dashboard-widgets.json` and are never held between requests (the worst case
//! has no room): each method reads the file through the storage the impacts use (`read_capped`,
//! size first), does its work and drops what it read, as `impact_ops.rs` does.

use super::{Home, new_id};
use crate::dashboard::{
    self, Kind, MAX_WIDGETS, MAX_WIDGETS_FILE_BYTES, NewWidget, Target, Widget,
};
use crate::devices::{Id, Random};
use crate::engine::{DASHBOARD_FILE, Storage};
use crate::equipments::rules;
use crate::failure::{Failure, Outcome};

fn widget_not_found() -> Failure {
    Failure::new(404, "Widget not found")
}

fn unreadable(reason: String) -> Failure {
    log::error!("dashboard: the widgets cannot be read: {reason}");
    Failure::new(500, "Cannot read the dashboard")
}

impl Home {
    /// True when the equipment or the zone of the widget still exists.
    fn widget_has_target(&self, widget: &Widget) -> bool {
        match widget.kind {
            Kind::Equipment => widget
                .equipment_id
                .is_some_and(|id| self.equipments.get_by_id(&id).is_some()),
            Kind::Zone => widget
                .zone_id
                .is_some_and(|id| self.zones.get(&id).is_some()),
        }
    }

    /// The widgets in the file; none when it is missing, over its cap or does not parse (logged
    /// once). A storage that cannot be read is the error.
    fn read_file_widgets(&self, storage: &dyn Storage) -> Result<Vec<Widget>, String> {
        // A file over its cap comes back as none, as a missing one: telling them apart would read
        // it whole. The storage says it, once per file (`warn_over_cap_once`).
        let text = storage.read_capped(DASHBOARD_FILE, MAX_WIDGETS_FILE_BYTES)?;
        let Some(text) = text else {
            return Ok(Vec::new());
        };
        match dashboard::parse_file(&text) {
            Ok(list) => Ok(list),
            Err(reason) => {
                self.warn_widgets(&reason);
                Ok(Vec::new())
            }
        }
    }

    fn warn_widgets(&self, reason: &str) {
        if !self.widgets_warned.replace(true) {
            log::warn!("dashboard: no widget, {DASHBOARD_FILE} is not valid: {reason}");
        }
    }

    /// The widgets whose equipment or zone exists, at most `MAX_WIDGETS`. An orphan (a deletion
    /// that could not write the file, a backup was reading it) is left out: it never counts
    /// toward the caps and the next write drops it.
    fn read_widgets(&self, storage: &dyn Storage) -> Result<Vec<Widget>, String> {
        let mut list = self.read_file_widgets(storage)?;
        list.retain(|w| self.widget_has_target(w));
        list.truncate(MAX_WIDGETS);
        Ok(list)
    }

    /// `GET /dashboard/widgets`: the widgets ordered, read for one answer; a storage that cannot
    /// be read gives none, logged.
    pub fn list_widgets(&self, storage: &dyn Storage) -> Vec<Widget> {
        let mut list = self.read_widgets(storage).unwrap_or_else(|reason| {
            log::warn!("dashboard: no widget, the file cannot be read: {reason}");
            Vec::new()
        });
        dashboard::sort(&mut list);
        list
    }

    /// Writes the file from `list`, in chunks of one widget. A backup that reads the files, or a
    /// restore that waits for the restart, refuses it (409); a failure is 500 and the file is as
    /// it was (the storage replaces a file whole or not at all).
    fn write_widgets(&self, storage: &dyn Storage, list: &[Widget]) -> Outcome<()> {
        let state = self.backup_state();
        if state.is_pending() {
            return Err(Failure::new(409, "A restore waits for the restart"));
        }
        let Some(_writing) = state.try_write() else {
            return Err(Failure::new(409, "A backup is running, try again"));
        };
        storage
            .write(DASHBOARD_FILE, &mut dashboard::chunks(list))
            .map_err(|reason| {
                log::error!("dashboard: {reason}");
                Failure::new(500, "Cannot save the dashboard")
            })?;
        self.widgets_warned.set(false);
        Ok(())
    }

    /// The factory reset: the file is deleted, not rewritten (a zone widget of the root zone
    /// would survive the zones' deletion). A failure (a backup is reading the files) is logged:
    /// the widgets left name no equipment and no zone, bar the root zone's.
    pub(super) fn remove_widgets_file(&self) {
        let Some(storage) = self.impact_storage() else {
            return;
        };
        let state = self.backup_state();
        let Some(_writing) = state.try_write().filter(|_| !state.is_pending()) else {
            log::warn!("dashboard: widgets file not deleted, a backup or a restore is on");
            return;
        };
        if let Err(reason) = storage.remove(DASHBOARD_FILE) {
            log::warn!("dashboard: widgets file not deleted: {reason}");
        }
        self.widgets_warned.set(false);
    }

    /// `POST /dashboard/widgets`: Sowel's existence checks (400), then the box's: a type it does
    /// not serve (400), a full dashboard (409).
    pub fn create_widget(
        &self,
        storage: &dyn Storage,
        new: NewWidget,
        now: u64,
        random: Random,
    ) -> Outcome<Widget> {
        let bad = |message: &str| Failure::new(400, message);
        match &new.target {
            Target::Equipment(id) => {
                let item = self
                    .equipments
                    .get(id)
                    .ok_or_else(|| bad("Equipment not found"))?;
                if !rules::has_rules(item.equipment.kind) {
                    return Err(bad("Equipment type not supported on the dashboard"));
                }
            }
            Target::Zone { zone, .. } => {
                self.zones.find(zone).ok_or_else(|| bad("Zone not found"))?;
            }
            Target::Recipe(instance) => {
                Id::parse(instance)
                    .and_then(|id| self.recipes.get(&id))
                    .ok_or_else(|| bad("Recipe instance not found"))?;
                // No recipe of the box declares a tile.
                return Err(bad("Recipe declares no tile"));
            }
        }
        let mut list = self.read_widgets(storage).map_err(unreadable)?;
        let widget = dashboard::add(&mut list, new_id(random)?, new, now)?;
        self.write_widgets(storage, &list)?;
        Ok(widget)
    }

    /// `PATCH /dashboard/widgets/:id`: 404 first, then the body (Sowel's order); an empty patch
    /// answers the widget and writes nothing. The body is the request's, parsed here for that.
    pub fn patch_widget(&self, storage: &dyn Storage, id: &str, body: &[u8]) -> Outcome<Widget> {
        let id = Id::parse(id).ok_or_else(widget_not_found)?;
        let mut list = self.read_widgets(storage).map_err(unreadable)?;
        let at = list
            .iter()
            .position(|w| w.id == id)
            .ok_or_else(widget_not_found)?;
        let patch = dashboard::parse_patch(body)?;
        if patch.is_empty() {
            return Ok(list.swap_remove(at));
        }
        let widget = dashboard::apply(&mut list, at, patch)?;
        self.write_widgets(storage, &list)?;
        Ok(widget)
    }

    /// `DELETE /dashboard/widgets/:id`: 404 when there is none.
    pub fn delete_widget(&self, storage: &dyn Storage, id: &str) -> Outcome<()> {
        let id = Id::parse(id).ok_or_else(widget_not_found)?;
        let mut list = self.read_widgets(storage).map_err(unreadable)?;
        let before = list.len();
        list.retain(|w| w.id != id);
        if list.len() == before {
            return Err(widget_not_found());
        }
        self.write_widgets(storage, &list)
    }

    /// `PUT /dashboard/widgets/order`: each listed id gets its index; nothing is written when
    /// none changes.
    pub fn order_widgets(&self, storage: &dyn Storage, order: &[String]) -> Outcome<()> {
        let mut list = self.read_widgets(storage).map_err(unreadable)?;
        if dashboard::reorder(&mut list, order) {
            self.write_widgets(storage, &list)?;
        }
        Ok(())
    }

    /// Removes the widgets `gone` names (an equipment or a zone deleted); nothing is written when
    /// none matches. A failure is logged: the deletion it follows is not undone.
    pub(super) fn drop_widgets(&self, gone: impl Fn(&Widget) -> bool) {
        let Some(storage) = self.impact_storage() else {
            return;
        };
        let storage: &dyn Storage = &*storage;
        let mut list = match self.read_file_widgets(storage) {
            Ok(list) => list,
            Err(reason) => {
                log::warn!("dashboard: the widgets cannot be read to drop some: {reason}");
                return;
            }
        };
        let before = list.len();
        list.retain(|w| !gone(w) && self.widget_has_target(w));
        if list.len() != before
            && let Err(e) = self.write_widgets(storage, &list)
        {
            log::warn!("dashboard: widgets not dropped: {}", e.message);
        }
    }
}
