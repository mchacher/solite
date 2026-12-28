//! The recipes that fit a room (spec 063): for each recipe of the catalogue, the room's equipments
//! against the entry's `needs`, and for an installed recipe the settings filled from the room.
//! Computed on demand from what the home holds, never kept.

use serde::Serialize;
use serde_json::{Map, Value};

use super::Home;
use crate::devices::Id;
use crate::recipes::install::catalogue::Entry;
use crate::update::Version;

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
    /// neither, and so is a recipe that already has an instance holding this zone. At most `MAX_ENTRIES` (the catalogue's bound).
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
                    room.categories.push(item.category_of(binding, data));
                }
            }
        }
        let firmware = crate::update::Version::parse(crate::VERSION);
        let zone_text = zone.to_string();
        Some(choose(
            self.install.catalogue.entries(),
            &zone,
            &room,
            firmware,
            |id| self.recipes.recipe_info_text(id),
            |id| {
                self.recipes.instances().any(|instance| {
                    instance.recipe_id == id
                        && serde_json::from_str::<Value>(&instance.params).is_ok_and(|params| {
                            params
                                .as_object()
                                .is_some_and(|o| o.values().any(|v| v.as_str() == Some(&zone_text)))
                        })
                })
            },
        ))
    }
}

/// The proposals for a room from the catalogue's entries: the rules of `recipe_proposals`, apart
/// from what the home holds (`info_of`: an installed recipe's definition; `instantiated`: the
/// recipe already has an instance in this zone, so it is not proposed twice).
fn choose<'a>(
    entries: &'a [Entry],
    zone: &Id,
    room: &Room,
    firmware: Option<Version>,
    info_of: impl Fn(&str) -> Option<String>,
    instantiated: impl Fn(&str) -> bool,
) -> Vec<RecipeProposal<'a>> {
    let mut out = Vec::new();
    for entry in entries {
        if entry.needs.is_empty() || !entry.needs.iter().all(|need| need_met(need, room)) {
            continue;
        }
        if let (Some(min), Some(now)) = (entry.min_version(), firmware)
            && min > now
        {
            continue;
        }
        if instantiated(&entry.id) {
            continue;
        }
        let info = info_of(&entry.id).and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let params = match &info {
            Some(info) => match fill(info, zone, room) {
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
    out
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
    fn a_light_recipe_waits_until_the_relay_is_said_to_be_a_light() {
        // Spec 118: a relay proposed as `switch` meets no light need.
        let light = needs(&["light_onoff", "light_dimmable", "light_color"]);
        assert!(!need_met(&light, &room(&["switch"], &[])));
        assert!(need_met(&light, &room(&["light_onoff"], &[])));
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

    fn entries() -> Vec<Entry> {
        let one = |id: &str, needs: Value, min: Option<&str>| {
            let mut e = json!({"id": id, "version": "1.0.0", "name": id, "description": "d",
                "size": 10, "sha256": "ab".repeat(32), "url": "https://example.com/x.srs",
                "needs": needs});
            if let Some(min) = min {
                e["minVersion"] = json!(min);
            }
            e
        };
        let list = vec![
            one("motion", json!([["data:motion"], ["light_onoff"]]), None),
            one("switch", json!([["button"], ["light_onoff"]]), None),
            one("future", json!([["light_onoff"]]), Some("99.0.0")),
            json!({"id": "plain", "version": "1.0.0", "name": "p", "description": "d",
                "size": 10, "sha256": "ab".repeat(32), "url": "https://example.com/y.srs"}),
        ];
        let body = serde_json::to_vec(&json!({"format": 1, "recipes": list})).unwrap();
        crate::recipes::install::catalogue::parse(&body).unwrap()
    }

    fn ids<'a>(list: &'a [RecipeProposal<'a>]) -> Vec<&'a str> {
        list.iter().map(|p| p.recipe_id).collect()
    }

    #[test]
    fn the_catalogue_is_matched_against_the_room() {
        let list = entries();
        let zone = test_id();
        let firmware = Version::parse("1.0.0");
        let none = |_: &str| None;
        let never = |_: &str| false;
        // A light and a motion data: motion-light only (no button, a newer firmware, no needs).
        let r = room(&["light_onoff"], &["motion"]);
        assert_eq!(
            ids(&choose(&list, &zone, &r, firmware, none, never)),
            ["motion"]
        );
        // A button and a light, no motion: switch-light only.
        let r = room(&["light_onoff", "button"], &[]);
        assert_eq!(
            ids(&choose(&list, &zone, &r, firmware, none, never)),
            ["switch"]
        );
        // Nothing the needs ask for.
        let r = room(&["sensor"], &["temperature"]);
        assert!(choose(&list, &zone, &r, firmware, none, never).is_empty());
        // A box newer than the entry's minimum proposes it too.
        let r = room(&["light_onoff"], &[]);
        let newer = Version::parse("100.0.0");
        assert_eq!(
            ids(&choose(&list, &zone, &r, newer, none, never)),
            ["future"]
        );
    }

    #[test]
    fn a_recipe_already_instantiated_in_the_room_is_not_proposed_again() {
        let list = entries();
        let zone = test_id();
        let r = room(&["light_onoff"], &["motion"]);
        let held = |_: &str| false;
        assert_eq!(
            choose(&list, &zone, &r, Version::parse("1.0.0"), |_| None, held).len(),
            1
        );
        let done = |id: &str| id == "motion";
        assert!(choose(&list, &zone, &r, Version::parse("1.0.0"), |_| None, done).is_empty());
    }

    #[test]
    fn an_installed_recipe_gets_its_params_and_a_not_installed_one_none() {
        let list = entries();
        let zone = test_id();
        let r = room(&["light_onoff"], &["motion"]);
        let held = |id: &str| (id == "motion").then(|| info().to_string());
        let out = choose(&list, &zone, &r, Version::parse("1.0.0"), held, |_| false);
        assert!(out[0].installed && out[0].params.is_some());
        let out = choose(
            &list,
            &zone,
            &r,
            Version::parse("1.0.0"),
            |_| None,
            |_| false,
        );
        assert!(!out[0].installed && out[0].params.is_none());
    }
}
