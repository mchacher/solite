//! Modes (spec 061): Sowel's `Mode` and `ModeWithDetails` (`src/shared/types.ts`) and the rules of
//! `src/modes/mode-manager.ts`: named states, not exclusive, kept with their `active` flag. A
//! mode's impacts per zone (spec 071, `impacts`) are not held here: they live in a file the home
//! reads when it needs them. No calendar, no triggers (`docs/sowel-subset.md`). Groups (Sowel's
//! spec 219): modes sharing a group exclude each other. No I/O: the caller writes.

pub mod impacts;

pub use impacts::{
    Action, Kind, MAX_ACTION_VALUE_BYTES, MAX_IMPACT_ACTIONS, MAX_IMPACT_BODY_BYTES, MAX_IMPACTS,
    MAX_IMPACTS_FILE_BYTES, ZoneModeImpact,
};

use serde::{Deserialize, Serialize, Serializer};

use crate::devices::{Id, iso, iso_option};
use crate::failure::{Failure, Outcome};

/// Modes kept; one past it is refused (400). Eight modes of at most about 700 bytes each.
pub const MAX_MODES: usize = 8;
/// The longest group name, in characters (Sowel's `MODE_GROUP_MAX_LENGTH`).
pub const MAX_GROUP_CHARS: usize = 50;

/// A group name as Sowel's `normalizeGroup` reads it: trimmed, empty means none, at most
/// `MAX_GROUP_CHARS` characters (400 `Mode group longer than 50 characters`).
pub fn normalize_group(text: &str) -> Outcome<Option<String>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_GROUP_CHARS {
        return Err(Failure::new(
            400,
            format!("Mode group longer than {MAX_GROUP_CHARS} characters"),
        ));
    }
    Ok(Some(trimmed.to_string()))
}

/// Sowel's `Mode`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    pub id: Id,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Modes sharing a group exclude each other; absent when ungrouped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub active: bool,
    /// The last activation; absent when never activated.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "iso_option")]
    pub activated_at: Option<u64>,
    #[serde(with = "iso")]
    pub created_at: u64,
    #[serde(with = "iso")]
    pub updated_at: u64,
}

/// What `POST /modes` gives.
#[derive(Debug, Default)]
pub struct NewMode {
    pub name: String,
    pub icon: Option<String>,
    pub description: Option<String>,
    pub group: Option<String>,
}

/// What `PUT /modes/:id` gives: each field absent (keep) or its new value; for `icon` and
/// `description` the inner `None` is JSON `null`.
#[derive(Debug, Default)]
pub struct ModeUpdate {
    pub name: Option<String>,
    pub icon: Option<Option<String>>,
    pub description: Option<Option<String>>,
    /// `Some(None)`: leaves the group.
    pub group: Option<Option<String>>,
}

/// Sowel's `ModeWithDetails`: the mode and its impacts, picked from those read for the answer.
#[derive(Serialize)]
pub struct WithDetails<'a> {
    #[serde(flatten)]
    pub mode: &'a Mode,
    impacts: Vec<&'a ZoneModeImpact>,
}

impl<'a> WithDetails<'a> {
    pub fn new(mode: &'a Mode, impacts: &'a [ZoneModeImpact]) -> Self {
        WithDetails {
            mode,
            impacts: impacts.iter().filter(|i| i.mode_id == mode.id).collect(),
        }
    }
}

/// `GET /modes`: the modes with details, in the order given, and the impacts read for them.
pub struct List<'a>(pub Vec<&'a Mode>, pub &'a [ZoneModeImpact]);

impl Serialize for List<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|m| WithDetails::new(m, self.1)))
    }
}

/// The modes, at most `MAX_MODES`.
#[derive(Debug, Clone, Default)]
pub struct Modes {
    items: Vec<Mode>,
}

fn not_found(id: &str) -> Failure {
    Failure::new(404, format!("Mode not found: {id}"))
}

impl Modes {
    pub fn new() -> Self {
        Modes::default()
    }

    /// The modes read from storage: a second mode with the same id is dropped, and at most
    /// `MAX_MODES` are kept. True when something was dropped (the caller then writes the file).
    pub fn from_list(list: Vec<Mode>) -> (Self, bool) {
        let before = list.len();
        let mut items: Vec<Mode> = Vec::new();
        for mode in list {
            if items.len() < MAX_MODES && !items.iter().any(|m| m.id == mode.id) {
                items.push(mode);
            }
        }
        let repaired = items.len() != before;
        (Modes { items }, repaired)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The modes in the order they were made.
    pub fn list(&self) -> &[Mode] {
        &self.items
    }

    /// The modes by exact name, byte by byte (SQLite's `ORDER BY name`).
    pub fn by_name(&self) -> Vec<&Mode> {
        let mut items: Vec<&Mode> = self.items.iter().collect();
        crate::sort::sort_by(&mut items, |a, b| a.name.cmp(&b.name));
        items
    }

    pub fn get(&self, id: &Id) -> Option<&Mode> {
        self.items.iter().find(|m| m.id == *id)
    }

    /// A mode by the id as written; a text that is no id finds none.
    pub fn find(&self, id: &str) -> Option<&Mode> {
        Id::parse(id).and_then(|id| self.get(&id))
    }

    fn find_mut(&mut self, id: &str) -> Outcome<&mut Mode> {
        let parsed = Id::parse(id).ok_or_else(|| not_found(id))?;
        self.items
            .iter_mut()
            .find(|m| m.id == parsed)
            .ok_or_else(|| not_found(id))
    }

    pub fn create(&mut self, input: NewMode, now: u64, id: Id) -> Outcome<Mode> {
        if self.items.len() >= MAX_MODES {
            return Err(Failure::new(400, format!("Too many modes ({MAX_MODES})")));
        }
        let mode = Mode {
            id,
            name: input.name,
            icon: input.icon,
            description: input.description,
            group: input.group,
            active: false,
            activated_at: None,
            created_at: now,
            updated_at: now,
        };
        self.items.push(mode.clone());
        Ok(mode)
    }

    /// Updates a mode. The modes it switched off are given too: an active mode moved into a group
    /// that has an active mode keeps the most recently activated of them, a tie to this one (a
    /// mode never activated counts as the oldest).
    pub fn update(&mut self, id: &str, input: ModeUpdate, now: u64) -> Outcome<(Mode, Vec<Mode>)> {
        let mode = self.find_mut(id)?;
        let was_active = mode.active;
        let old_group = mode.group.clone();
        if let Some(name) = input.name {
            mode.name = name;
        }
        if let Some(icon) = input.icon {
            mode.icon = icon;
        }
        if let Some(description) = input.description {
            mode.description = description;
        }
        if let Some(group) = input.group {
            mode.group = group;
        }
        mode.updated_at = now;
        let (moved, group, mode_id) = (mode.group.clone(), mode.group.clone(), mode.id);
        let mut off = Vec::new();
        if let (true, Some(group)) = (was_active, group)
            && moved != old_group
        {
            off = self.resolve_group(&group, mode_id, now);
        }
        let mode = self.get(&mode_id).cloned().ok_or_else(|| not_found(id))?;
        Ok((mode, off))
    }

    fn resolve_group(&mut self, group: &str, prefer: Id, now: u64) -> Vec<Mode> {
        let active: Vec<(Id, Option<u64>)> = self
            .items
            .iter()
            .filter(|m| m.active && m.group.as_deref() == Some(group))
            .map(|m| (m.id, m.activated_at))
            .collect();
        let Some(&first) = active.first() else {
            return Vec::new();
        };
        if active.len() < 2 {
            return Vec::new();
        }
        let keep = active.iter().fold(first, |best, &m| {
            if m.1 > best.1 || (m.1 == best.1 && m.0 == prefer) {
                m
            } else {
                best
            }
        });
        self.deactivate_where(
            |m| m.active && m.group.as_deref() == Some(group) && m.id != keep.0,
            now,
        )
    }

    fn deactivate_where(&mut self, which: impl Fn(&Mode) -> bool, now: u64) -> Vec<Mode> {
        let mut off = Vec::new();
        for mode in self.items.iter_mut().filter(|m| which(m)) {
            mode.active = false;
            mode.updated_at = now;
            off.push(mode.clone());
        }
        off
    }

    /// Deletes a mode and gives it back.
    pub fn delete(&mut self, id: &str) -> Outcome<Mode> {
        let found = self.find_mut(id)?.id;
        let at = self.items.iter().position(|m| m.id == found);
        match at {
            Some(at) => Ok(self.items.remove(at)),
            None => Err(not_found(id)),
        }
    }

    /// Sets the `active` flag and gives the changes in the order of their events, each with the
    /// state it took: activating a grouped mode first switches off the other active modes of its
    /// group. Empty when the mode already was so (Sowel then does nothing and sends no event).
    pub fn set_active(&mut self, id: &str, active: bool, now: u64) -> Outcome<Vec<(Mode, bool)>> {
        let mode = self.find_mut(id)?;
        if mode.active == active {
            return Ok(Vec::new());
        }
        mode.active = active;
        mode.updated_at = now;
        if active {
            mode.activated_at = Some(now);
        }
        let (mode_id, group) = (mode.id, mode.group.clone());
        let mut changes = Vec::new();
        if let (true, Some(group)) = (active, group) {
            let off = self.deactivate_where(
                |m| m.active && m.group.as_deref() == Some(&group) && m.id != mode_id,
                now,
            );
            changes.extend(off.into_iter().map(|m| (m, false)));
        }
        let mode = self.get(&mode_id).cloned().ok_or_else(|| not_found(id))?;
        changes.push((mode, active));
        Ok(changes)
    }

    /// The modes as the JSON list that is saved.
    pub fn to_json(&self) -> Result<String, String> {
        crate::devices::to_json(&self.items).ok_or_else(|| "cannot serialise the modes".into())
    }
}

/// The modes read back from the JSON `Modes::to_json` wrote.
pub fn parse_list(json: &str) -> Result<Vec<Mode>, String> {
    serde_json::from_str(json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Id {
        Id::from_random([n; 16])
    }

    #[test]
    fn a_file_is_repaired_to_the_bound_and_without_duplicates() {
        let mut modes = Modes::new();
        for n in 0..MAX_MODES as u8 {
            modes
                .create(
                    NewMode {
                        name: format!("m{n}"),
                        ..Default::default()
                    },
                    1,
                    id(n),
                )
                .unwrap();
        }
        assert_eq!(
            modes
                .create(NewMode::default(), 1, id(99))
                .unwrap_err()
                .status,
            400
        );
        let mut list = modes.list().to_vec();
        list.push(list[0].clone());
        list.push(Mode {
            id: id(50),
            ..list[0].clone()
        });
        let (kept, repaired) = Modes::from_list(list);
        assert!(repaired);
        assert_eq!(kept.len(), MAX_MODES);
    }
}
