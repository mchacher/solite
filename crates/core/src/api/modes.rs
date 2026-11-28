//! `/modes` (Sowel's `src/api/routes/modes.ts`, spec 061): list, read, create, update, delete,
//! activate, deactivate. The impacts, the calendar and the triggers are not served (`docs/
//! sowel-subset.md`). Unknown fields are refused, as the other routes do.

use super::input::{self, Fields};
use super::{Request, Response, error, failure, json, method_not_allowed, no_content};
use crate::devices::Random;
use crate::failure::Failure;
use crate::failure::Outcome;
use crate::home::Home;
use crate::modes::{List, ModeUpdate, NewMode, WithDetails, normalize_group};

const FIELDS: [&str; 4] = ["name", "icon", "description", "group"];

pub fn route(
    home: &mut Home,
    segments: &[&str],
    request: &Request,
    now: u64,
    random: Random,
) -> Response {
    match (segments, request.method) {
        (["modes"], "GET") => json(200, &List(home.modes().by_name())),
        (["modes"], "POST") => create(home, request.body, now, random),
        (["modes"], _) => method_not_allowed(),
        (["modes", id], "GET") => match home.modes().find(id) {
            Some(mode) => json(200, &WithDetails::new(mode)),
            None => error(404, "Mode not found"),
        },
        (["modes", id], "PUT") => update(home, id, request.body, now),
        (["modes", id], "DELETE") => match home.delete_mode(id) {
            Ok(()) => no_content(),
            Err(e) => failure(&e),
        },
        (["modes", _], _) => method_not_allowed(),
        (["modes", id, "activate"], "POST") => switch(home, id, true, now),
        (["modes", id, "deactivate"], "POST") => switch(home, id, false, now),
        (["modes", _, "activate" | "deactivate"], _) => method_not_allowed(),
        _ => error(404, "Not found"),
    }
}

fn switch(home: &mut Home, id: &str, active: bool, now: u64) -> Response {
    match home.set_mode_active(id, active, now) {
        Ok(()) => json(200, &serde_json::json!({ "ok": true })),
        Err(e) => failure(&e),
    }
}

/// The fields of a body, checked.
struct Parsed {
    name: Option<String>,
    icon: input::Clearable,
    description: input::Clearable,
    /// Absent, or the group as normalised (`null` and blank text leave it).
    group: Option<Option<String>>,
}

fn parse(fields: &Fields) -> Outcome<Parsed> {
    input::refuse_unknown(fields, &FIELDS)?;
    let name = match input::string(fields, "name")? {
        Some(text) => Some(input::name(&text)?),
        None => None,
    };
    let (icon, description) = input::text_fields(fields)?;
    let group = match fields.get("group") {
        None => None,
        Some(serde_json::Value::Null) => Some(None),
        Some(serde_json::Value::String(text)) => Some(normalize_group(text)?),
        Some(_) => return Err(Failure::new(400, "Mode group must be a string")),
    };
    Ok(Parsed {
        name,
        icon,
        description,
        group,
    })
}

fn create(home: &mut Home, body: &[u8], now: u64, random: Random) -> Response {
    let result = input::object(body).and_then(|fields| {
        let parsed = parse(&fields)?;
        let name = parsed.name.ok_or_else(|| input::missing_field("name"))?;
        home.create_mode(
            NewMode {
                name,
                icon: parsed.icon.flatten(),
                description: parsed.description.flatten(),
                group: parsed.group.flatten(),
            },
            now,
            random,
        )
    });
    match result {
        Ok(mode) => json(201, &mode),
        Err(e) => failure(&e),
    }
}

fn update(home: &mut Home, id: &str, body: &[u8], now: u64) -> Response {
    let result = input::object(body).and_then(|fields| {
        let parsed = parse(&fields)?;
        home.update_mode(
            id,
            ModeUpdate {
                name: parsed.name,
                icon: parsed.icon,
                description: parsed.description,
                group: parsed.group,
            },
            now,
        )
    });
    match result {
        Ok(mode) => json(200, &mode),
        Err(e) => failure(&e),
    }
}
