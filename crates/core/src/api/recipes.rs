//! `/recipes`, `/recipe-instances` and `/plugins` (Sowel's `src/api/routes/recipes.ts`). Each route answers at
//! once: an order a recipe sends is not waited for. `GET /recipe-instances` is streamed by the
//! caller (`ListCursor::recipe_instances`).

use serde_json::{Map, Value};

use super::{Reply, Request, Response, error, failure, json, method_not_allowed};
use crate::devices::Random;
use crate::home::{Home, new_id};
use crate::recipes::MAX_LOG_ENTRIES;
use crate::recipes::task::RecipeWriteTicket;

/// The text of a body that is not what the route takes (Sowel's Fastify says more; the text is
/// not part of the contract).
const INVALID_BODY: &str = "Invalid body";

/// The body as a JSON object.
fn object(body: &[u8]) -> Option<Map<String, Value>> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(fields)) => Some(fields),
        _ => None,
    }
}

/// `limit` of the query: a positive whole number, at most `MAX_LOG_ENTRIES`; anything else is
/// `MAX_LOG_ENTRIES`.
fn limit_of(query: &str) -> usize {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("limit="))
        .and_then(|text| text.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .map_or(MAX_LOG_ENTRIES, |n| n.min(MAX_LOG_ENTRIES))
}

pub fn route(home: &mut Home, segments: &[&str], request: &Request) -> Response {
    let query = request.path.split_once('?').map_or("", |(_, query)| query);
    match (segments, request.method) {
        (["recipes"], "GET") => json(200, &home.recipes().recipe_infos()),
        (["recipes"], _) => method_not_allowed(),
        (["recipes", id], "GET") => match home.recipes().recipe_info(id) {
            Some(info) => json(200, &info),
            None => error(404, "Recipe not found"),
        },
        (["recipes", _], _) => method_not_allowed(),
        // The writes of an instance are `write`'s: tickets for the recipes' task, answered by the
        // caller of the router (`dispatch` returns them before it gets here).
        (["recipe-instances"], "POST") | (["recipe-instances", _], "PUT" | "DELETE") => {
            error(501, "Recipe writes need the recipes task")
        }
        (["recipe-instances"], _) => method_not_allowed(),
        (["recipe-instances", _], _) => method_not_allowed(),
        (["recipe-instances", _, "enable" | "disable"], "POST") => {
            error(501, "Recipe writes need the recipes task")
        }
        (["recipe-instances", id, "actions"], "POST") => action(home, id, request.body),
        (["recipe-instances", id, "log"], "GET") => {
            json(200, &home.recipes().log(id, limit_of(query)))
        }
        (
            [
                "recipe-instances",
                _,
                "enable" | "disable" | "actions" | "log",
            ],
            _,
        ) => method_not_allowed(),
        _ => error(404, "Not found"),
    }
}

/// `/plugins` (Sowel's `src/api/routes/plugins.ts`, the recipe part): the installed recipes and
/// the store. The `POST` routes are the streaming handler's (`Reply::RecipeJob`,
/// `Reply::CatalogueRefresh`): only their other methods are answered here.
pub fn plugins(home: &mut Home, segments: &[&str], request: &Request) -> Response {
    match (segments, request.method) {
        (["plugins"], "GET") => json(200, &home.installed_plugins()),
        (["plugins", "store"], "GET") => json(200, &home.store_entries()),
        (["plugins"] | ["plugins", "store"], _) => method_not_allowed(),
        _ => error(404, "Not found"),
    }
}

/// The writes of a recipe instance, checked as before (the body: 400 `Invalid body`) and turned into
/// a ticket for the recipes' task (spec 099, R6): `POST /recipe-instances`, `PUT` and `DELETE
/// /recipe-instances/:id`, `POST .../enable` and `.../disable`. `None` for any other route. The id
/// of a new instance is made here, under the lock the router holds.
pub fn write(
    segments: &[&str],
    request: &Request,
    random: Random,
    _home: &mut Home,
) -> Option<Reply> {
    let ticket = match (segments, request.method) {
        (["recipe-instances"], "POST") => create(request.body, random),
        (["recipe-instances", id], "PUT") => update(id, request.body),
        (["recipe-instances", id], "DELETE") => Ok(RecipeWriteTicket::delete((*id).to_string())),
        (["recipe-instances", id, "enable"], "POST") => {
            Ok(RecipeWriteTicket::set_enabled((*id).to_string(), true))
        }
        (["recipe-instances", id, "disable"], "POST") => {
            Ok(RecipeWriteTicket::set_enabled((*id).to_string(), false))
        }
        _ => return None,
    };
    Some(match ticket {
        Ok(ticket) => Reply::RecipeWrite(ticket),
        Err(response) => Reply::Whole(response),
    })
}

fn create(body: &[u8], random: Random) -> Result<RecipeWriteTicket, Response> {
    let Some(mut fields) = object(body) else {
        return Err(error(400, INVALID_BODY));
    };
    let recipe_id = match fields.get("recipeId") {
        Some(Value::String(text)) if !text.is_empty() => text.clone(),
        _ => return Err(error(400, INVALID_BODY)),
    };
    let Some(params @ Value::Object(_)) = fields.remove("params") else {
        return Err(error(400, INVALID_BODY));
    };
    let id = new_id(random).map_err(|e| failure(&e))?;
    Ok(RecipeWriteTicket::create(recipe_id, params, id))
}

fn update(id: &str, body: &[u8]) -> Result<RecipeWriteTicket, Response> {
    let Some(mut fields) = object(body) else {
        return Err(error(400, INVALID_BODY));
    };
    let Some(params @ Value::Object(_)) = fields.remove("params") else {
        return Err(error(400, INVALID_BODY));
    };
    Ok(RecipeWriteTicket::update(id.to_string(), params))
}

fn action(home: &mut Home, id: &str, body: &[u8]) -> Response {
    let Some(fields) = object(body) else {
        return error(400, INVALID_BODY);
    };
    match fields.get("action") {
        Some(Value::String(text)) if !text.is_empty() => {}
        _ => return error(400, INVALID_BODY),
    }
    if fields.get("payload").is_some_and(|p| !p.is_object()) {
        return error(400, INVALID_BODY);
    }
    match home.recipes().action(id) {
        Ok(()) => json(200, &serde_json::json!({ "ok": true })),
        Err(e) => failure(&e),
    }
}
