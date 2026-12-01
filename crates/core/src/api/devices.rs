//! `/devices` (Sowel's `src/api/routes/devices.ts`).

use serde_json::Value;

use super::input::{self, Fields};
use super::{Request, Response, error, failure, json, method_not_allowed, no_content};
use crate::devices::MAX_NAME_CHARS;
use crate::equipments::{Proposal, propose_all};
use crate::home::Home;

pub fn route(home: &mut Home, segments: &[&str], request: &Request, now: u64) -> Response {
    match (segments, request.method) {
        (["devices"], _) => method_not_allowed(),
        (["devices", id], "GET") => get(home, id),
        (["devices", id, "equipment-proposal"], "GET") => proposal(home, id),
        (["devices", _, "equipment-proposal"], _) => method_not_allowed(),
        (["devices", id], "PUT") => update(home, id, request.body, now),
        (["devices", id], "DELETE") => delete(home, id, now),
        (["devices", _], _) => method_not_allowed(),
        _ => error(404, "Not found"),
    }
}

fn not_found() -> Response {
    error(404, "Device not found")
}

fn get(home: &Home, id: &str) -> Response {
    home.devices
        .get(id)
        .map_or_else(not_found, |device| json(200, device))
}

/// `GET /devices/:id/equipment-proposal` (Solite's own, spec 063): the equipment a paired device
/// suggests, for the interface to create once the room is picked. Nothing is created here.
fn proposal(home: &Home, id: &str) -> Response {
    let Some(device) = home.devices.get(id) else {
        return not_found();
    };
    let mut found = propose_all(device).into_iter();
    let Some(first) = found.next() else {
        return error(404, "No equipment to propose");
    };
    let describe = |found: &Proposal| {
        let data: Vec<Value> = found
            .data
            .iter()
            .map(|(id, alias)| {
                serde_json::json!({"deviceDataId": id.to_string(), "alias": &**alias})
            })
            .collect();
        let orders: Vec<Value> = found
            .orders
            .iter()
            .map(|(id, alias)| {
                serde_json::json!({"deviceOrderId": id.to_string(), "alias": &**alias})
            })
            .collect();
        let name = match &found.suffix {
            Some(suffix) => format!("{} {suffix}", device.device.name),
            None => device.device.name.to_string(),
        };
        serde_json::json!({
            "type": found.kind.as_str(),
            "name": name,
            "dataBindings": data,
            "orderBindings": orders,
        })
    };
    let mut answer = describe(&first);
    // One more equipment per other output of a multi-output relay (spec 093); absent otherwise.
    let more: Vec<Value> = found.map(|p| describe(&p)).collect();
    if !more.is_empty() {
        answer["more"] = Value::Array(more);
    }
    json(200, &answer)
}

fn delete(home: &mut Home, id: &str, now: u64) -> Response {
    // The engine is still identifying or setting up this device: it would come back at once.
    if home
        .devices
        .get(id)
        .is_some_and(|item| home.pairing().is_busy_source(&item.device.source_device_id))
    {
        return error(409, "Device is being paired");
    }
    if home.remove_device(id, now) {
        no_content()
    } else {
        not_found()
    }
}

/// `PUT`: `name` (1 to `MAX_NAME_CHARS` characters) and `zoneId` (a zone, or `null`). The whole
/// body is checked before anything changes.
fn update(home: &mut Home, id: &str, body: &[u8], now: u64) -> Response {
    let fields: Fields = match input::object(body) {
        Ok(fields) => fields,
        Err(e) => return failure(&e),
    };
    if let Err(e) = input::refuse_unknown(&fields, &["name", "zoneId"]) {
        return failure(&e);
    }
    if fields.is_empty() {
        return error(400, "Nothing to update");
    }
    let name = match fields.get("name") {
        None => None,
        Some(Value::String(name)) => {
            let name = name.trim();
            if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
                return error(400, "Invalid name");
            }
            Some(name.to_string())
        }
        Some(_) => return error(400, "Invalid name"),
    };
    let zone = match fields.get("zoneId") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(text)) => Some(Some(text.as_str())),
        Some(_) => return failure(&input::invalid_field("zoneId")),
    };
    if home.devices.get(id).is_none() {
        return not_found();
    }
    // The zone is checked before the name is written: a refused body changes nothing.
    if let Some(Some(text)) = zone
        && home.zones().find(text).is_none()
    {
        return error(404, "Zone not found");
    }
    if let Some(name) = name
        && home.devices.rename(id, &name, now).is_none()
    {
        return not_found();
    }
    match zone {
        Some(zone) => match home.set_device_zone(id, zone, now) {
            Ok(device) => json(200, &device),
            Err(e) => failure(&e),
        },
        None => home
            .devices
            .get(id)
            .map_or_else(not_found, |item| json(200, &item.device)),
    }
}
