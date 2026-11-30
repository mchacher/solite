//! `/dashboard/widgets` (Sowel's `src/api/routes/dashboard.ts`, spec 075): list, create, update,
//! delete, reorder. Unknown fields of a body are ignored, as Sowel's routes do (the other routes
//! of the box refuse them). No refusal while attached to Sowel: the interface's client refuses the
//! writes (D91). The widgets are read from their file for each request and dropped with the
//! answer.

use super::{Request, Response, error, failure, json, method_not_allowed, no_content};
use crate::dashboard::{self, MAX_WIDGETS_FILE_BYTES, Widget};
use crate::devices::Random;
use crate::engine::Storage;
use crate::home::Home;

pub fn route(
    home: &mut Home,
    segments: &[&str],
    request: &Request,
    now: u64,
    random: Random,
) -> Response {
    let writes = matches!(request.method, "POST" | "PATCH" | "PUT");
    if writes && request.body.len() > MAX_WIDGETS_FILE_BYTES {
        return error(413, "Body too large");
    }
    match (segments, request.method) {
        (["dashboard", "widgets"], "GET") => match home.impact_storage() {
            Some(files) => json(200, &home.list_widgets(&*files)),
            None => json(200, &Vec::<Widget>::new()),
        },
        (["dashboard", "widgets"], "POST") => create(home, request.body, now, random),
        (["dashboard", "widgets"], _) => method_not_allowed(),
        (["dashboard", "widgets", "order"], "PUT") => order(home, request.body),
        (["dashboard", "widgets", id], "PATCH") => with_files(home, |home, files| {
            match home.patch_widget(files, id, request.body) {
                Ok(widget) => json(200, &widget),
                Err(e) => failure(&e),
            }
        }),
        (["dashboard", "widgets", id], "DELETE") => {
            with_files(home, |home, files| match home.delete_widget(files, id) {
                Ok(()) => no_content(),
                Err(e) => failure(&e),
            })
        }
        (["dashboard", "widgets", _], _) => method_not_allowed(),
        _ => error(404, "Not found"),
    }
}

/// Runs a route that needs the storage; 500 where none was given.
fn with_files(home: &mut Home, run: impl FnOnce(&mut Home, &dyn Storage) -> Response) -> Response {
    match home.impact_storage() {
        Some(files) => run(home, &*files),
        None => error(500, "The dashboard is not kept here"),
    }
}

fn create(home: &mut Home, body: &[u8], now: u64, random: Random) -> Response {
    let new = match dashboard::parse_create(body) {
        Ok(new) => new,
        Err(e) => return failure(&e),
    };
    with_files(home, |home, files| {
        match home.create_widget(files, new, now, random) {
            Ok(widget) => json(201, &widget),
            Err(e) => failure(&e),
        }
    })
}

fn order(home: &mut Home, body: &[u8]) -> Response {
    let ids = match dashboard::parse_order(body) {
        Ok(ids) => ids,
        Err(e) => return failure(&e),
    };
    with_files(home, |home, files| match home.order_widgets(files, &ids) {
        Ok(()) => json(200, &serde_json::json!({ "ok": true })),
        Err(e) => failure(&e),
    })
}
