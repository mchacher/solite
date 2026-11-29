//! `/modes` (Sowel's `src/api/routes/modes.ts`, spec 061): list, read, create, update, delete,
//! activate, deactivate; the impacts (spec 071): set, remove, apply to a zone, and a zone's list
//! (`/zones/:id/mode-impacts`, called from `zones.rs`). The calendar and the triggers are not
//! served (`docs/sowel-subset.md`). Unknown fields are refused, as the other routes do. The
//! impacts are read from their file for each request and dropped with the answer.

use super::input::{self, Fields};
use super::{Request, Response, error, failure, json, method_not_allowed, no_content};
use crate::devices::Random;
use crate::failure::Failure;
use crate::failure::Outcome;
use crate::home::Home;
use crate::modes::impacts::parse_body;
use crate::modes::{List, ModeUpdate, NewMode, WithDetails, ZoneModeImpact, normalize_group};

const FIELDS: [&str; 4] = ["name", "icon", "description", "group"];

pub fn route(
    home: &mut Home,
    segments: &[&str],
    request: &Request,
    now: u64,
    random: Random,
) -> Response {
    match (segments, request.method) {
        (["modes"], "GET") => {
            let impacts = read_all(home);
            json(200, &List(home.modes().by_name(), &impacts))
        }
        (["modes"], "POST") => create(home, request.body, now, random),
        (["modes"], _) => method_not_allowed(),
        (["modes", id], "GET") => match home.modes().find(id) {
            Some(mode) => {
                let impacts = match home.impact_storage() {
                    Some(files) => home.impacts_of_mode(&*files, &mode.id),
                    None => Vec::new(),
                };
                json(200, &WithDetails::new(mode, &impacts))
            }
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
        (["modes", id, "impacts", zone], "PUT") => set_impact(home, id, zone, request.body, random),
        (["modes", id, "impacts", zone], "DELETE") => with_files(home, |home, files| {
            match home.remove_mode_impact(files, id, zone) {
                Ok(()) => no_content(),
                Err(e) => failure(&e),
            }
        }),
        (["modes", _, "impacts", _], _) => method_not_allowed(),
        (["modes", id, "apply-to-zone", zone], "POST") => {
            with_files(home, |home, files| {
                match home.apply_mode_to_zone(files, id, zone, now) {
                    Ok(()) => json(200, &serde_json::json!({ "ok": true })),
                    Err(e) => failure(&e),
                }
            })
        }
        (["modes", _, "apply-to-zone", _], _) => method_not_allowed(),
        _ => error(404, "Not found"),
    }
}

/// Every impact, read for one answer; none where no storage was given.
fn read_all(home: &Home) -> Vec<ZoneModeImpact> {
    match home.impact_storage() {
        Some(files) => home.all_mode_impacts(&*files),
        None => Vec::new(),
    }
}

/// Runs a route that needs the impacts' storage; 500 where none was given.
fn with_files(
    home: &mut Home,
    run: impl FnOnce(&mut Home, &dyn crate::engine::Storage) -> Response,
) -> Response {
    match home.impact_storage() {
        Some(files) => run(home, &*files),
        None => error(500, "Mode impacts are not kept here"),
    }
}

/// `GET /zones/:zoneId/mode-impacts`.
pub(super) fn zone_impacts(home: &Home, zone: &str) -> Response {
    let Some(files) = home.impact_storage() else {
        return match home.zones().find(zone) {
            Some(_) => json(200, &Vec::<ZoneModeImpact>::new()),
            None => error(404, "Zone not found"),
        };
    };
    match home.zone_mode_impacts(&*files, zone) {
        Ok(list) => json(200, &list),
        Err(e) => failure(&e),
    }
}

fn set_impact(home: &mut Home, id: &str, zone: &str, body: &[u8], random: Random) -> Response {
    let actions = match parse_body(body) {
        Ok(actions) => actions,
        Err(e) => return failure(&e),
    };
    with_files(home, |home, files| {
        match home.set_mode_impact(files, id, zone, actions, random) {
            Ok(impact) => json(200, &impact),
            Err(e) => failure(&e),
        }
    })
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
