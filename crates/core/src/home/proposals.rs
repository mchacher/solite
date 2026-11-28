//! The recipes that fit a room (spec 063): for each recipe of the catalogue, the room's equipments
//! against the entry's `needs`, and for an installed recipe the settings filled from the room.
//! Computed on demand from what the home holds, never kept.

use serde::Serialize;
use serde_json::{Map, Value};

use super::Home;
use crate::devices::Id;

/// One recipe that fits a room, as `GET /zones/:id/recipe-proposals` serves it. `params` is the
/// body's `params` for `POST /recipe-instances`: present when the recipe is installed and the room
/// fills every required slot, `null` when it still has to be installed.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeProposal<'a> {
    recipe_id: &'a str,
    name: &'a str,
    description: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<&'a str>,
    repo: &'a str,
    installed: bool,
    params: Option<Value>,
}

/// What a room holds, as the rules read it.
struct Room<'a> {
    /// Each enabled equipment of the room: its id and its type's name.
    equipments: Vec<(Id, &'static str)>,
    /// The category of every data its equipments bind (`motion`, `temperature`...).
    categories: Vec<&'a str>,
}

/// True when the room meets one need of a `needs` list: one of its alternatives is an equipment
/// type the room has, or `data:<category>` for a data the room's equipments bind.
fn need_met(alternatives: &[String], room: &Room) -> bool {
    alternatives
        .iter()
        .any(|alternative| match alternative.strip_prefix("data:") {
            Some(category) => room.categories.contains(&category),
            None => room.equipments.iter().any(|(_, kind)| kind == alternative),
        })
}

/// The equipment types a slot's constraint names (`equipmentType`: one name or a list).
fn types_of(slot: &Value) -> Vec<&str> {
    match slot.pointer("/constraints/equipmentType") {
        Some(Value::String(one)) => vec![one.as_str()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// The settings of an instance made from a room: the zone slot is the room, each equipment slot
/// takes the room's equipments of the types its constraint names (all of them for a list slot,
/// the first otherwise), a required slot with a default takes it. `None` when a required slot
/// cannot be filled, as the recipe then needs the user's settings.
fn fill(info: &Value, zone: &Id, room: &Room) -> Option<Value> {
    let slots = info.get("slots")?.as_array()?;
    let mut params = Map::new();
    for slot in slots {
        let Some(id) = slot.get("id").and_then(Value::as_str) else {
            continue;
        };
        let required = slot.get("required") == Some(&Value::Bool(true));
        match slot.get("type").and_then(Value::as_str) {
            Some("zone") => {
                params.insert(id.to_string(), Value::String(zone.to_string()));
            }
            Some("equipment") => {
                let types = types_of(slot);
                let found: Vec<Value> = room
                    .equipments
                    .iter()
                    .filter(|(_, kind)| types.contains(kind))
                    .map(|(equipment, _)| Value::String(equipment.to_string()))
                    .collect();
                if found.is_empty() {
                    if required {
                        return None;
                    }
                    continue;
                }
                let value = if slot.get("list") == Some(&Value::Bool(true)) {
                    Value::Array(found)
                } else {
                    found.into_iter().next()?
                };
                params.insert(id.to_string(), value);
            }
            _ if required => {
                params.insert(id.to_string(), slot.get("defaultValue")?.clone());
            }
            _ => {}
        }
    }
    Some(Value::Object(params))
}

impl Home {
    /// The recipes of the catalogue that fit a zone, in the catalogue's order; `None` for a zone
    /// that does not exist. An entry with no `needs` is never proposed; one for a newer firmware
    /// neither. At most `MAX_ENTRIES` (the catalogue's bound).
    pub fn recipe_proposals(&self, zone: &str) -> Option<Vec<RecipeProposal<'_>>> {
        let zone = self.zones.find(zone)?.id;
        let mut room = Room {
            equipments: Vec::new(),
            categories: Vec::new(),
        };
        for item in self.equipments.list() {
            if item.equipment.zone_id != zone || !item.equipment.enabled {
                continue;
            }
            room.equipments
                .push((item.equipment.id, item.equipment.kind.as_str()));
            for binding in &item.data_bindings {
                if let Some((_, data)) = self.devices.data_of(&binding.device_data_id) {
                    room.categories.push(&data.category);
                }
            }
        }
        let firmware = crate::update::Version::parse(crate::VERSION);
        let mut out = Vec::new();
        for entry in self.install.catalogue.entries() {
            if entry.needs.is_empty() || !entry.needs.iter().all(|need| need_met(need, &room)) {
                continue;
            }
            if let (Some(min), Some(now)) = (entry.min_version(), firmware)
                && min > now
            {
                continue;
            }
            let info = self
                .recipes
                .recipe_info_text(&entry.id)
                .and_then(|text| serde_json::from_str::<Value>(&text).ok());
            let params = match &info {
                Some(info) => match fill(info, &zone, &room) {
                    Some(params) => Some(params),
                    // Installed, and the room does not make a whole instance: left to the form.
                    None => continue,
                },
                None => None,
            };
            out.push(RecipeProposal {
                recipe_id: &entry.id,
                name: &entry.name,
                description: &entry.description,
                icon: entry.icon.as_deref(),
                repo: &entry.repo,
                installed: info.is_some(),
                params,
            });
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU8, Ordering};

    fn test_id() -> Id {
        static N: AtomicU8 = AtomicU8::new(1);
        Id::from_random([N.fetch_add(1, Ordering::Relaxed); 16])
    }

    fn room(kinds: &[&'static str], categories: &[&'static str]) -> Room<'static> {
        Room {
            equipments: kinds.iter().map(|k| (test_id(), *k)).collect(),
            categories: categories.to_vec(),
        }
    }

    fn needs(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_need_is_met_by_any_alternative_type_or_data_category() {
        let r = room(&["sensor", "light_dimmable"], &["motion"]);
        assert!(need_met(&needs(&["data:motion"]), &r));
        assert!(need_met(&needs(&["light_onoff", "light_dimmable"]), &r));
        assert!(!need_met(&needs(&["button"]), &r));
        assert!(!need_met(&needs(&["data:temperature"]), &r));
        assert!(!need_met(&[], &r));
    }

    fn info() -> Value {
        json!({"slots": [
            {"id": "zone", "type": "zone", "required": true},
            {"id": "lights", "type": "equipment", "required": true, "list": true,
             "constraints": {"equipmentType": ["light_onoff", "light_dimmable"]}},
            {"id": "timeout", "type": "duration", "required": true, "defaultValue": "10m"},
            {"id": "lux", "type": "number", "required": false},
            {"id": "buttons", "type": "equipment", "required": false, "list": true,
             "constraints": {"equipmentType": "button"}},
            {"id": "one", "type": "equipment", "required": false,
             "constraints": {"equipmentType": "light_onoff"}}
        ]})
    }

    #[test]
    fn the_slots_are_filled_from_the_room() {
        let r = room(&["light_onoff", "light_dimmable", "button"], &[]);
        let zone = test_id();
        let params = fill(&info(), &zone, &r).unwrap();
        assert_eq!(params["zone"], zone.to_string());
        assert_eq!(params["lights"].as_array().unwrap().len(), 2);
        assert_eq!(params["buttons"].as_array().unwrap().len(), 1);
        assert_eq!(params["one"], r.equipments[0].0.to_string());
        assert_eq!(params["timeout"], "10m");
        assert!(params.get("lux").is_none());
    }

    #[test]
    fn a_required_slot_the_room_cannot_fill_gives_no_settings() {
        let zone = test_id();
        assert!(fill(&info(), &zone, &room(&["button"], &[])).is_none());
        let mut no_default = info();
        no_default["slots"][2]
            .as_object_mut()
            .unwrap()
            .remove("defaultValue");
        assert!(fill(&no_default, &zone, &room(&["light_onoff"], &[])).is_none());
    }
}
