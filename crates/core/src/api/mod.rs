//! Sowel's routes for devices, zones, equipments, recipes and settings (`src/api/routes/{devices,
//! zones,equipments,recipes,settings}.ts` of the Sowel repository), and Solite's own routes, as a pure
//! function: a request in, a status and a JSON body out. The host (or the box) only moves bytes.
//! The time and the random bytes come from the caller.

mod auth;
mod dashboard;
mod devices;
pub mod drain;
mod equipments;
mod health;
mod history;
pub use health::format_uptime;
pub(crate) mod input;
mod modes;
mod orders;
mod pairing;
mod recipes;
mod settings;
mod slots;
mod sowel;
pub mod static_files;
mod system;
mod users;
mod zones;

pub use crate::home::{CHUNK_ITEMS, ListCursor};
pub use crate::portal::routes::SetupReply;
pub use orders::{WAIT_MS, order_response, zone_order_response};
pub use slots::{MAX_WORKERS, SlotGuard, Slots};
pub use static_files::{StaticFile, content_type};
pub(crate) use system::version_response;

use std::sync::Mutex;

use serde_json::{Map, Value};

use crate::backup::BackupTicket;
use crate::devices::{Random, lock, to_json};
use crate::failure::Failure;
use crate::home::Home;
use crate::orders::{OrderWait, ZoneOrderTicket};
use crate::recipes::install::{Op, RecipeTicket};
use crate::recipes::task::RecipeWriteTicket;
use crate::supervisor::{Mode, Watched};
use crate::update::release::ReleaseTicket;

/// Request bodies over this many bytes are refused (413): 32 KB, the longest script, and the 128
/// bytes of its signed file's header (spec 053), so that a signed file of 32 KB of source passes.
pub const MAX_BODY_BYTES: usize = 32 * 1024 + crate::update::HEADER_BYTES;

/// How long the box's HTTP server (one task) waits for the next bytes of a request, in seconds
/// (ESP-IDF's `recv_wait_timeout`). A client that sends its headers and never the body holds that
/// task for this long, and every other request waits behind it. The wait is per receive, an
/// inactivity gap and not a total: 2 s keeps a 2 MiB upload over Wi-Fi working, and stays above
/// the 1 s that curl waits after `Expect: 100-continue` before sending the body. esp-idf-svc
/// hardcodes 5 s.
pub const HTTPD_RECV_WAIT_SECS: u16 = 2;

const PREFIX: &str = "/api/v1";

/// The routes this module serves, as (method, path): a segment starting with `:` is a
/// parameter. The `/ws` upgrade is the host's, not listed. The router is a `match` on path
/// segments, so a route added there and missing here is not caught by a test (the contract check
/// of spec 027 reads this table); every route listed is tested to answer something other than
/// the route-level `Not found`.
pub const ROUTES: &[(&str, &str)] = &[
    ("GET", "/api/v1/devices"),
    ("GET", "/api/v1/devices/:id"),
    ("GET", "/api/v1/devices/:id/equipment-proposal"),
    ("PUT", "/api/v1/devices/:id"),
    ("DELETE", "/api/v1/devices/:id"),
    ("GET", "/api/v1/zones"),
    ("POST", "/api/v1/zones"),
    ("GET", "/api/v1/zones/aggregation"),
    ("GET", "/api/v1/zones/:id"),
    ("GET", "/api/v1/zones/:id/recipe-proposals"),
    ("POST", "/api/v1/zones/:id/orders/:orderKey"),
    ("PUT", "/api/v1/zones/:id"),
    ("DELETE", "/api/v1/zones/:id"),
    ("GET", "/api/v1/modes"),
    ("POST", "/api/v1/modes"),
    ("GET", "/api/v1/modes/:id"),
    ("PUT", "/api/v1/modes/:id"),
    ("DELETE", "/api/v1/modes/:id"),
    ("POST", "/api/v1/modes/:id/activate"),
    ("POST", "/api/v1/modes/:id/deactivate"),
    ("PUT", "/api/v1/modes/:id/impacts/:zoneId"),
    ("DELETE", "/api/v1/modes/:id/impacts/:zoneId"),
    ("POST", "/api/v1/modes/:id/apply-to-zone/:zoneId"),
    ("GET", "/api/v1/zones/:zoneId/mode-impacts"),
    ("GET", "/api/v1/dashboard/widgets"),
    ("POST", "/api/v1/dashboard/widgets"),
    ("PATCH", "/api/v1/dashboard/widgets/:id"),
    ("DELETE", "/api/v1/dashboard/widgets/:id"),
    ("PUT", "/api/v1/dashboard/widgets/order"),
    ("GET", "/api/v1/equipments"),
    ("POST", "/api/v1/equipments"),
    ("GET", "/api/v1/equipments/:id"),
    ("PUT", "/api/v1/equipments/:id"),
    ("DELETE", "/api/v1/equipments/:id"),
    ("POST", "/api/v1/equipments/:id/data-bindings"),
    ("PATCH", "/api/v1/equipments/:id/data-bindings/:bindingId"),
    ("DELETE", "/api/v1/equipments/:id/data-bindings/:bindingId"),
    ("POST", "/api/v1/equipments/:id/order-bindings"),
    ("DELETE", "/api/v1/equipments/:id/order-bindings/:bindingId"),
    ("POST", "/api/v1/equipments/:id/orders/:alias"),
    ("GET", "/api/v1/recipes"),
    ("GET", "/api/v1/recipes/:id"),
    ("GET", "/api/v1/plugins"),
    ("GET", "/api/v1/plugins/store"),
    ("POST", "/api/v1/plugins/store/refresh"),
    ("POST", "/api/v1/plugins/install"),
    ("POST", "/api/v1/plugins/:id/update"),
    ("POST", "/api/v1/plugins/:id/uninstall"),
    ("GET", "/api/v1/recipe-instances"),
    ("POST", "/api/v1/recipe-instances"),
    ("PUT", "/api/v1/recipe-instances/:id"),
    ("DELETE", "/api/v1/recipe-instances/:id"),
    ("POST", "/api/v1/recipe-instances/:id/enable"),
    ("POST", "/api/v1/recipe-instances/:id/disable"),
    ("POST", "/api/v1/recipe-instances/:id/actions"),
    ("GET", "/api/v1/recipe-instances/:id/log"),
    ("GET", "/api/v1/settings"),
    ("PUT", "/api/v1/settings"),
    ("GET", "/api/v1/settings/timezones"),
    ("GET", "/api/v1/system/timezone"),
    ("GET", "/api/v1/integrations/solite/permit-join"),
    ("POST", "/api/v1/integrations/solite/permit-join"),
    ("GET", "/api/v1/auth/status"),
    ("POST", "/api/v1/auth/setup"),
    ("POST", "/api/v1/auth/login"),
    ("POST", "/api/v1/auth/refresh"),
    ("POST", "/api/v1/auth/logout"),
    ("POST", "/api/v1/system/factory-reset"),
    ("GET", "/api/v1/system/sowel"),
    ("DELETE", "/api/v1/system/sowel"),
    ("POST", "/api/v1/system/sowel/pairing-code"),
    ("POST", "/api/v1/system/sowel/pair"),
    ("GET", "/api/v1/system/version"),
    ("GET", "/api/v1/system/supervisor"),
    ("GET", "/api/v1/system/resources"),
    ("GET", "/api/v1/system/health"),
    ("POST", "/api/v1/system/update"),
    ("POST", "/api/v1/system/version/check"),
    ("POST", "/api/v1/system/restart"),
    ("GET", "/api/v1/health"),
    ("GET", "/api/v1/history/:id"),
    ("GET", "/api/v1/history/:id/:alias"),
    ("GET", "/api/v1/history/sparkline/:id/:alias"),
    ("GET", "/api/v1/backup"),
    ("POST", "/api/v1/backup"),
    ("GET", "/api/v1/users"),
    ("POST", "/api/v1/users"),
    ("PUT", "/api/v1/users/:id"),
    ("DELETE", "/api/v1/users/:id"),
    ("GET", "/api/v1/me"),
    ("PUT", "/api/v1/me"),
    ("PUT", "/api/v1/me/preferences"),
    ("PUT", "/api/v1/me/password"),
];

/// Who can reach the server: it decides which `Host` headers are accepted (spec 022, D33).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach<'a> {
    /// The Mac host: `Host` is `127.0.0.1:<port>` or `localhost:<port>`.
    Loopback,
    /// The box, on the home's network: private addresses and the box's own name (`solite-<6
    /// hex>`) are accepted.
    /// `address` is the local address of the request's own connection, when the adapter could
    /// read it (spec 103); the `Host` rule ignores it.
    Lan {
        name: &'a str,
        address: Option<std::net::Ipv4Addr>,
    },
    /// A request that came in through the setup hotspot (spec 101, D127): any `Host`, served by
    /// `handle_setup` only; the home's router answers it 403.
    Setup { name: &'a str },
}

/// One HTTP request, as the host read it.
#[derive(Debug)]
pub struct Request<'a> {
    pub method: &'a str,
    /// The path, with its query string if any (`GET /equipments` reads `type`).
    pub path: &'a str,
    /// The `Host` header, if any.
    pub host: Option<&'a str>,
    /// The port the server listens on: the only `Host` ports accepted.
    pub port: u16,
    /// Who can reach the server.
    pub reach: Reach<'a>,
    /// The `Content-Type` header, if any.
    pub content_type: Option<&'a str>,
    /// The `Authorization` header, if any (`Bearer <access token>`), read by `handle_guarded`.
    pub authorization: Option<&'a str>,
    /// The declared length of the body (spec 039): `Some(0)` for a request with neither
    /// `Content-Length` nor `Transfer-Encoding` too, `None` for a chunked body. It tells the
    /// update route's two forms apart: an empty body pulls the latest release.
    pub content_length: Option<u64>,
    /// At most `MAX_BODY_BYTES + 1` bytes are needed to see that it is too long.
    pub body: &'a [u8],
}

/// What a request is answered with: a whole response, a list streamed from a cursor (status
/// 200, `application/json; charset=utf-8`), or an order to wait for.
#[derive(Debug)]
pub enum Reply {
    Whole(Response),
    List(ListCursor),
    /// An order put in the home's queue (spec 011): the caller releases the home, then waits for
    /// the radio loop's answer with `OrderWait::wait` and turns it into a response with
    /// `order_response`.
    Order(OrderWait),
    /// A zone order checked and listed (spec 072): the caller releases the home, then runs
    /// `zone_order_response`, which sends the orders one at a time, taking the home for each.
    ZoneOrder(ZoneOrderTicket),
    /// A file of the interface (`/`, `/assets/<name>`): the host opens it under its `--ui` folder
    /// and streams it. The path is already checked.
    Static(StaticFile),
    /// A refusal (404, 405) of a path of the interface: a whole response like `Whole`, but the host
    /// adds the interface's security headers to it.
    StaticError(Response),
    /// `POST /system/update` with its gate and content type passed (spec 032, R6): the body is the
    /// signed update file, not read yet. The caller streams it into `Updates::install` (the host
    /// from its server's reader, the box from its socket), the home's lock being released.
    Update,
    /// `POST /system/update` with an empty body (spec 039, R4): pull the latest release. The
    /// caller runs `ReleaseTicket::pull`, the lock being released.
    UpdatePull(ReleaseTicket),
    /// `POST /system/version/check` with its gate passed (spec 039, R2): the caller runs
    /// `ReleaseTicket::check`, the lock being released.
    VersionCheck(ReleaseTicket),
    /// `POST /system/restart` with its gate passed and nothing to interrupt (spec 043, D79): the
    /// caller answers Sowel's 200 `{"success": true, "message": "Restarting"}`, then restarts the box as after an update (the
    /// host cannot: 501).
    Restart,
    /// `POST /test/hang/<thread>` of a build with the feature `watch-hooks` (spec 081 R6), admin
    /// only: the caller answers 202, then makes that thread hang (the firmware's hook). Never
    /// returned without the feature.
    Hang(Watched),
    /// `GET /backup` with its gate passed (spec 035, R1): the caller reads the header
    /// `X-Backup-Password` and calls `BackupTicket::export`, then streams the archive it returns,
    /// the home's lock being released.
    BackupExport(BackupTicket),
    /// `POST /plugins/install`, `/plugins/:id/update` or `/plugins/:id/uninstall` with its gate
    /// passed (spec 042 R3): the caller runs `RecipeTicket::run` on its job thread, the home's lock
    /// being released. The file of an upload is an ordinary body (at most 32 KB and a header), in the ticket.
    RecipeJob(RecipeTicket),
    /// `POST /plugins/store/refresh` with its gate passed (spec 042 R2.4): the caller runs
    /// `RecipeTicket::run`, as for a job.
    CatalogueRefresh(RecipeTicket),
    /// A write of a recipe instance (create, change, delete, enable, disable), its gate passed and
    /// its body read (spec 099, R6): the thread that received the request releases the home, hands
    /// the ticket to the recipes' task (`TaskInbox::submit_write`) and answers what it gives back.
    /// The recipes' task runs it, with no lock held while a recipe is called.
    RecipeWrite(RecipeWriteTicket),
    /// `GET /history/<id>/<alias>` or `GET /history/sparkline/<id>/<alias>` (spec 116, R3.4): the
    /// plan copied from the home; the caller releases the home, then answers with
    /// `HistoryTicket::response`, which reads the history's ring file (on the box on a thread whose
    /// stack is in internal RAM, D59).
    HistoryRead(crate::history::HistoryTicket),
    /// `POST /backup` with its gate, content type, presence and pairing checks passed: the
    /// body is the archive, not read yet. The caller calls `BackupTicket::restore` with its
    /// reader, the lock being released. `wifi`: `?wifi=true` was given; `accounts`:
    /// `?accounts=true` was given (spec 108).
    BackupRestore {
        ticket: BackupTicket,
        wifi: bool,
        accounts: bool,
    },
}

/// The answer: a status, and a JSON body (`None` for 204). The content type is
/// `application/json; charset=utf-8` whenever there is a body.
#[derive(Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: Option<String>,
}

/// A JSON object of text fields, built by insertion: `Map::from_iter` sorts with `std`'s sort, a
/// copy of its own in the firmware (spec 106).
fn object(fields: &[(&str, &str)]) -> Map<String, Value> {
    let mut map = Map::new();
    for (key, value) in fields {
        map.insert((*key).to_string(), Value::from(*value));
    }
    map
}

pub(crate) fn error(status: u16, message: &str) -> Response {
    Response {
        status,
        body: Some(Value::Object(object(&[("error", message)])).to_string()),
    }
}

pub(crate) fn failure(failure: &Failure) -> Response {
    match failure.code {
        None => error(failure.status, &failure.message),
        Some(code) => Response {
            status: failure.status,
            body: Some(
                Value::Object(object(&[("error", code), ("message", &failure.message)]))
                    .to_string(),
            ),
        },
    }
}

pub(crate) fn json<T: serde::Serialize>(status: u16, value: &T) -> Response {
    match to_json(value) {
        Some(body) => Response {
            status,
            body: Some(body),
        },
        None => error(500, "Internal error"),
    }
}

pub(crate) fn no_content() -> Response {
    Response {
        status: 204,
        body: None,
    }
}

pub(crate) fn method_not_allowed() -> Response {
    error(405, "Method not allowed")
}

/// The suffixes a home network gives the box's name, besides the bare name.
const NAME_SUFFIXES: [&str; 4] = [".local", ".lan", ".home", ".home.arpa"];

/// True when `host` is an IPv4 address of `10/8`, `172.16/12`, `192.168/16` or `127/8`.
pub(crate) fn private_ipv4(host: &str) -> bool {
    let mut octets = [0u8; 4];
    let mut count = 0;
    for part in host.split('.') {
        if count == 4 || part.is_empty() || part.len() > 3 {
            return false;
        }
        let Ok(octet) = part.parse::<u8>() else {
            return false;
        };
        octets[count] = octet;
        count += 1;
    }
    count == 4
        && match octets {
            [10, ..] | [127, ..] => true,
            [172, second, ..] => (16..=31).contains(&second),
            [192, 168, ..] => true,
            _ => false,
        }
}

/// True when the `Host` header is one the server accepts for this reach. Under `Loopback`:
/// `127.0.0.1:<port>` and `localhost:<port>`, so a page of another origin cannot reach the API
/// through a DNS name that points here. Under `Lan`, without case: a private IPv4 address,
/// `localhost`, the box's name (alone or with a home suffix) or its mDNS alias (`solite` and
/// `solite.local` only, spec 109: the names the box announces), the port, when given, being the
/// server's; anything else (a public address, an IPv6
/// literal, another name) is refused, which also stops DNS rebinding. The alias is accepted
/// whether or not the box holds it (D138): it is a local name no outside DNS gives, so it opens
/// no rebinding.
pub fn host_allowed(host: Option<&str>, port: u16, reach: Reach) -> bool {
    let Some(host) = host else {
        return false;
    };
    let host = host.trim().to_ascii_lowercase();
    match reach {
        Reach::Loopback => {
            host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
        }
        // The hotspot's captive DNS sends every name to the box; `handle_setup` decides what to do
        // with the host.
        Reach::Setup { .. } => true,
        Reach::Lan { name, .. } => {
            let (name_part, given_port) = match host.split_once(':') {
                Some((name_part, given)) => (name_part, Some(given)),
                None => (host.as_str(), None),
            };
            if given_port.is_some_and(|given| given.parse::<u16>().ok() != Some(port)) {
                return false;
            }
            let name = name.to_ascii_lowercase();
            let alias = crate::network::ALIAS;
            private_ipv4(name_part)
                || name_part == "localhost"
                || name_part == alias
                || name_part.strip_suffix(".local") == Some(alias)
                || (!name.is_empty()
                    && (name_part == name
                        || NAME_SUFFIXES
                            .iter()
                            .any(|suffix| name_part.strip_suffix(suffix) == Some(name.as_str()))))
        }
    }
}

/// Answers a request; the long lists are drained into one body (tests, tools). The host streams
/// them with `handle_stream`.
pub fn handle(home: &mut Home, request: &Request, now: u64, random: Random) -> Response {
    let reply = dispatch(home, request, now, random, false);
    drain(home, reply)
}

/// A reply as the plain handler answers it: a list drained into one body, what needs a streaming
/// caller, the recipes' task or the program refused (501, 404). The tests that run the recipes'
/// task themselves take the `RecipeWrite` before this.
pub fn drain(home: &mut Home, reply: Reply) -> Response {
    match reply {
        Reply::Whole(response) => response,
        // Not reachable: without the streaming handler, an order is refused before it is queued.
        Reply::Order(_) | Reply::ZoneOrder(_) => error(501, ORDERS_NEED_STREAMING),
        // The interface's files are the host's to send.
        Reply::Static(_) => error(404, "Not found"),
        Reply::StaticError(response) => response,
        // Not reachable: the plain handler refuses the route before the gate.
        Reply::Update | Reply::UpdatePull(_) | Reply::VersionCheck(_) => {
            error(501, UPDATES_NEED_STREAMING)
        }
        Reply::Restart => error(501, RESTARTS_NEED_STREAMING),
        // Not reachable: only the gate returns it.
        Reply::Hang(_) => error(404, "Not found"),
        Reply::RecipeJob(_) | Reply::CatalogueRefresh(_) => error(501, RECIPES_NEED_STREAMING),
        Reply::RecipeWrite(_) => error(501, RECIPE_WRITES_NEED_THE_TASK),
        Reply::BackupExport(_) | Reply::BackupRestore { .. } => error(501, BACKUPS_NEED_STREAMING),
        // The plain handler holds the home for the whole call: there is no lock to let go.
        Reply::HistoryRead(ticket) => ticket.response(),
        Reply::List(mut cursor) => {
            let mut body = String::new();
            loop {
                match cursor.next_chunk(home) {
                    Ok(Some(chunk)) => body.push_str(&chunk),
                    Ok(None) => break,
                    Err(_) => return error(500, "Internal error"),
                }
            }
            Response {
                status: 200,
                body: Some(body),
            }
        }
    }
}

/// Answers a request. `now` is the time in milliseconds since 1970 (UTC); `random` gives the
/// bytes of the ids of what is created. After a change, the zone aggregation is brought up to
/// date. `GET /devices` and `GET /equipments` answer a cursor: the caller serves its chunks,
/// taking the home for each one and never holding it while writing.
pub fn handle_stream(home: &mut Home, request: &Request, now: u64, random: Random) -> Reply {
    dispatch(home, request, now, random, true)
}

/// Answers a request behind Sowel's gate (spec 029, R4), taking the home's lock itself, phase by
/// phase: the `Host` check, the interface's files (public), then `/auth/status`, `/setup`, `/login`
/// and `/refresh` (public: the two that hash a password do it with the lock released), and every
/// other path of `/api/v1` after the gate (403 `Setup required`, 401 `Authentication required`,
/// 401 `Invalid or expired token`), before its body is read. A path outside `/api/v1` is 404. The
/// reply is returned with the lock released: serve a list's chunks and wait for an order as with
/// `handle_stream`. A pairing or a detach is written to `sowel.json` before the reply is returned
/// (D129), through the home's impact storage, with the lock released.
pub fn handle_guarded(home: &Mutex<Home>, request: &Request, now: u64, random: Random) -> Reply {
    // A request of the setup hotspot never reaches the home, whatever its token: a caller that
    // forgot `handle_setup` gets a refusal.
    if matches!(request.reach, Reach::Setup { .. }) {
        return Reply::Whole(error(403, "Wi-Fi setup only"));
    }
    let reply = guarded(home, request, now, random);
    if request.method != "GET" && is_sowel_link_path(request.path) {
        write_sowel_link(home);
    }
    reply
}

/// True for `/api/v1/system/sowel` and the paths under it.
fn is_sowel_link_path(path: &str) -> bool {
    let path = path.split(['?', '#']).next().unwrap_or("");
    path == "/api/v1/system/sowel" || path.starts_with("/api/v1/system/sowel/")
}

/// Writes the link now if the request changed it (nothing is written otherwise), so a box switched
/// off as Sowel reads the answer keeps the link Sowel was told of (D129). Both programs give the
/// home an impact storage in every mode; without one (a test) the saver writes it. A failure is
/// logged and the change stays marked for the saver (in safe mode, for the next change).
fn write_sowel_link(home: &Mutex<Home>) {
    let Some(storage) = lock(home).impact_storage() else {
        return;
    };
    match crate::engine::save_sowel_link(storage.as_ref(), home) {
        Ok(true) => log::info!("sowel: link written"),
        Ok(false) => {}
        Err(e) => log::error!("sowel: {e}"),
    }
}

fn guarded(home: &Mutex<Home>, request: &Request, now: u64, random: Random) -> Reply {
    if !host_allowed(request.host, request.port, request.reach) {
        return Reply::Whole(error(403, "Forbidden host"));
    }
    if let Some(reply) = static_files::route(request) {
        return reply;
    }
    let path = request.path.split(['?', '#']).next().unwrap_or("");
    let Some(rest) = path
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return Reply::Whole(error(404, "Not found"));
    };
    let segments: Vec<&str> = rest.split('/').collect();
    if auth::is_public(&segments) {
        if request.body.len() > MAX_BODY_BYTES {
            return Reply::Whole(error(413, "Body too large"));
        }
        if request.method == "POST" && !json_content_type(request.content_type) {
            return Reply::Whole(error(415, "Unsupported Media Type"));
        }
        if let Some(refusal) = depth_refusal(request) {
            return Reply::Whole(refusal);
        }
        return Reply::Whole(auth::route(
            &mut auth::Access::Shared(home),
            &segments,
            request,
            now,
            random,
        ));
    }
    // Sowel's pairing: no session yet, the code is the proof (rate limited apart from the login).
    if sowel::is_public(&segments) {
        if request.body.len() > MAX_BODY_BYTES {
            return Reply::Whole(error(413, "Body too large"));
        }
        if request.method == "POST" && !json_content_type(request.content_type) {
            return Reply::Whole(error(415, "Unsupported Media Type"));
        }
        if let Some(refusal) = depth_refusal(request) {
            return Reply::Whole(refusal);
        }
        let mut guard = lock(home);
        if let Some(refusal) = safe_mode_refusal(&guard, request) {
            return Reply::Whole(refusal);
        }
        return Reply::Whole(sowel::route(&mut guard, &segments, request, now, random));
    }
    // Sowel's `/health` is public and never 401: anonymous it answers liveness, with a live token
    // the rest (spec 065). A wrong token degrades to the anonymous answer.
    if segments.as_slice() == ["health"] {
        let mut guard = lock(home);
        guard.observe_wall(now);
        let token = request
            .authorization
            .and_then(|header| header.strip_prefix("Bearer "))
            .filter(|token| !token.is_empty());
        let inside = !guard.setup_required() && token.is_some_and(|t| guard.access_valid(t, now));
        if inside && request.method == "GET" {
            // The statuses of this turn, as the other routes compute them.
            if guard.devices.refresh_status(now) {
                guard.recompute(now);
            }
        }
        return Reply::Whole(health::answer(&guard, request.method, inside));
    }
    let mut guard = lock(home);
    let identity = match auth::gate(&mut guard, request, now) {
        Ok(identity) => identity,
        Err(refusal) => return Reply::Whole(refusal),
    };
    // Sowel's role gate (spec 077): what a `standard` session may write or read, before any body
    // is read.
    if let Some(refusal) = users::standard_refusal(&identity, request) {
        return Reply::Whole(refusal);
    }
    // The test hook of the thread watch (spec 081 R6): admin only, accepted in safe mode too.
    #[cfg(feature = "watch-hooks")]
    if let Some(reply) = hang_reply(request) {
        return reply;
    }
    // In safe mode nothing is accepted that would never run or never be saved (spec 036 R5); the
    // restore (`POST /backup`) is refused here, before its body is read.
    if let Some(refusal) = safe_mode_refusal(&guard, request) {
        return Reply::Whole(refusal);
    }
    // The check route reads no body (a body is ignored) and needs no content type (spec 039 R2):
    // answered before the JSON check, the ticket taken here under the lock.
    if is_version_check_path(request.path) {
        if request.method != "POST" {
            return Reply::Whole(method_not_allowed());
        }
        return match guard.release_ticket(true, now) {
            Ok(ticket) => Reply::VersionCheck(ticket),
            Err(e) => Reply::Whole(failure(&e)),
        };
    }
    // The recipe jobs and the refresh (spec 042): the ticket is taken here, under the lock, and the
    // job runs with the lock released.
    if let Some(reply) = recipe_job_reply(&guard, request, now) {
        return reply;
    }
    // The restart reads no body either (spec 043): refused while it would break an update, a
    // check, a backup or a probation, else the caller restarts.
    if is_restart_path(request.path) {
        if request.method != "POST" {
            return Reply::Whole(method_not_allowed());
        }
        return match guard.restart_refusal() {
            Some(message) => Reply::Whole(error(409, message)),
            None => Reply::Restart,
        };
    }
    // The update's body is a file of megabytes, streamed by the caller: no size or JSON check,
    // and the home is let go before the caller reads it. An empty body is the pull (spec 039).
    if is_update_request(request.method, request.path) {
        if request.content_length == Some(0) {
            return match guard.release_ticket(false, now) {
                Ok(ticket) => Reply::UpdatePull(ticket),
                Err(e) => Reply::Whole(failure(&e)),
            };
        }
        return if octet_stream_content_type(request.content_type) {
            Reply::Update
        } else {
            Reply::Whole(error(415, "Unsupported Media Type"))
        };
    }
    // The backup's routes: the gate has passed; the checks that need the home are made here, under
    // the lock, before any body is read (spec 035, R1).
    if is_backup_path(request.path) && matches!(request.method, "GET" | "POST") {
        return backup_reply(&mut guard, request);
    }
    // The accounts' routes know who asks, and hash outside the lock (spec 077): the guard is let go
    // and the route takes the lock phase by phase.
    if users::is_users_path(&segments) {
        if let Some(refusal) = body_refusal(request) {
            return Reply::Whole(refusal);
        }
        drop(guard);
        return Reply::Whole(users::route(
            &mut auth::Access::Shared(home),
            Some(&identity),
            &segments,
            request,
            now,
            random,
        ));
    }
    dispatch(&mut guard, request, now, random, true)
}

/// `POST /test/hang/<thread>` (spec 081 R6), only in a build with the feature `watch-hooks`:
/// `Reply::Hang` for an administrator (403 for a user: the role gate refuses every write that is
/// not in Sowel's standard allowlist before this runs), 404 for an unknown thread. `None` for any other path.
#[cfg(feature = "watch-hooks")]
fn hang_reply(request: &Request) -> Option<Reply> {
    let path = request.path.split(['?', '#']).next().unwrap_or("");
    let rest = path
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_prefix('/'))?;
    let segments: Vec<&str> = rest.split('/').collect();
    let ["test", "hang", name] = segments.as_slice() else {
        return None;
    };
    if request.method != "POST" {
        return Some(Reply::Whole(method_not_allowed()));
    }
    Some(match Watched::from_name(name) {
        Some(thread) => Reply::Hang(thread),
        None => Reply::Whole(error(404, "Not found")),
    })
}

/// The 503 of the safe mode (spec 036 R5, D58): every request that is not a `GET` but the
/// account's (`/auth/*`), the update's (`/system/update`, `/system/version/check`), the
/// restart's (`/system/restart`, spec 043, D79) and the link with Sowel's (`/system/sowel`, its
/// pairing code and its pairing: the link is made and broken from either side in safe mode too,
/// D129; `handle_guarded` writes the file before it answers, in every mode), while the engine is
/// stopped. `None` otherwise.
fn safe_mode_refusal(home: &Home, request: &Request) -> Option<Response> {
    if home.supervision().mode == Mode::Normal || request.method == "GET" {
        return None;
    }
    let path = request.path.split(['?', '#']).next().unwrap_or("");
    let rest = path
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_prefix('/'))?;
    let first = rest.split('/').next().unwrap_or("");
    let segments: Vec<&str> = rest.split('/').collect();
    if first == "auth"
        || matches!(segments.as_slice(), ["plugins", _, "uninstall"])
        || rest == "system/update"
        || rest == "system/version/check"
        || rest == "system/restart"
        || rest == "system/sowel"
        || rest == "system/sowel/pairing-code"
        || rest == "system/sowel/pair"
    {
        return None;
    }
    Some(error(503, SAFE_MODE_MESSAGE))
}

/// The body's message of the safe mode's 503.
pub const SAFE_MODE_MESSAGE: &str = "Safe mode: the engine is stopped";

/// The message of the 503 of a home that is not loaded (`Home::not_loaded`), on every route behind
/// the gate.
pub const NOT_LOADED_MESSAGE: &str = "Safe mode: the home is not loaded";

/// True for `/api/v1/backup`, with or without a query.
fn is_backup_path(path: &str) -> bool {
    path.split(['?', '#']).next() == Some("/api/v1/backup")
}

/// True for the two requests the servers must not read the body of before `handle_guarded` has
/// answered, because it is a file they stream: `POST /api/v1/system/update` (spec 032) and `POST
/// /api/v1/backup` (spec 035, moved to Sowel's path by spec 059).
pub fn is_streamed_request(method: &str, path: &str) -> bool {
    is_update_request(method, path) || (method == "POST" && is_backup_path(path))
}

/// The backup routes after the gate (R1), in order: a restore waiting for the restart 409, then
/// for the restore the content type 415, the presence 403 and the pairing window 409, then
/// another backup running 409. The lock is held by the caller and released with the reply.
fn backup_reply(home: &mut Home, request: &Request) -> Reply {
    let restore = request.method == "POST";
    if home.backup_state().is_pending() {
        return Reply::Whole(error(409, "A restore waits for the restart"));
    }
    if restore {
        if !octet_stream_content_type(request.content_type) {
            return Reply::Whole(error(415, "Unsupported Media Type"));
        }
        if !home.presence_confirmed() {
            return Reply::Whole(auth::confirm_required(home.presence_hint()));
        }
        if home.pairing_in_progress() {
            return Reply::Whole(error(409, "Pairing in progress"));
        }
    }
    match home.backup_begin(restore) {
        Err(e) => Reply::Whole(failure(&e)),
        Ok(ticket) if restore => Reply::BackupRestore {
            ticket,
            wifi: query_asked(request.path, "wifi=true"),
            accounts: query_asked(request.path, "accounts=true"),
        },
        Ok(ticket) => Reply::BackupExport(ticket),
    }
}

/// True when the query has this exact `name=true` pair.
fn query_asked(path: &str, pair: &str) -> bool {
    path.split_once('?').is_some_and(|(_, query)| {
        query
            .split('#')
            .next()
            .unwrap_or("")
            .split('&')
            .any(|p| p == pair)
    })
}

/// True for `/api/v1/system/version/check`, with or without a query.
fn is_version_check_path(path: &str) -> bool {
    path.split(['?', '#']).next() == Some("/api/v1/system/version/check")
}

/// True for `/api/v1/system/restart`, with or without a query.
fn is_restart_path(path: &str) -> bool {
    path.split(['?', '#']).next() == Some("/api/v1/system/restart")
}

/// True for `POST /api/v1/system/update`: the one request whose body the caller must not read
/// before `handle_guarded` has answered, and streams (spec 032, R6).
pub fn is_update_request(method: &str, path: &str) -> bool {
    method == "POST" && path.split(['?', '#']).next() == Some("/api/v1/system/update")
}

/// The interface's answer for the box's server (spec 023 R4.6): `None` when the path is not the
/// interface's (`/`, `/assets/<name>`), left to `handle_stream`; else, in the order of
/// `handle_stream`, 403 for a `Host` the reach refuses, then 405, 404 or the file to send. The
/// box's server calls it on its own task, without the home; the host keeps `handle_stream`.
pub fn static_reply(request: &Request) -> Option<Reply> {
    let reply = static_files::route(request)?;
    if !host_allowed(request.host, request.port, request.reach) {
        return Some(Reply::Whole(error(403, "Forbidden host")));
    }
    Some(reply)
}

/// Answers a request that came in through the setup hotspot (spec 101): the Wi-Fi page and its
/// files, a redirect for another host, the three routes of `portal::ROUTES`, 403 for anything
/// else. It takes the portal's lock only, never the home's.
pub fn handle_setup(
    portal: &Mutex<crate::portal::Portal>,
    request: &Request,
    now: u64,
) -> SetupReply {
    crate::portal::routes::handle(portal, request, now)
}

/// What the plain handlers answer to the update route: they cannot stream a body.
const UPDATES_NEED_STREAMING: &str = "Updates need the streaming handler";

/// What the plain handlers answer to the restart route: only the streaming handler checks what it
/// would interrupt.
const RESTARTS_NEED_STREAMING: &str = "Restart needs the streaming handler";

/// What the plain handlers answer to the recipe jobs: only the streaming handler takes the ticket.
const RECIPES_NEED_STREAMING: &str = "Recipe installs need the streaming handler";
/// A write of a recipe instance is run by the recipes' task, which the plain handler has not.
const RECIPE_WRITES_NEED_THE_TASK: &str = "Recipe writes need the recipes task";

/// The recipe job or refresh a path names (spec 042, at Sowel's `/plugins` since spec 059): `POST
/// /plugins/install`, `/plugins/store/refresh`, `/plugins/:id/update` and `/plugins/:id/uninstall`,
/// with or without a query.
fn recipe_job_path(path: &str) -> Option<Op> {
    let path = path.split(['?', '#']).next()?;
    let rest = path.strip_prefix(PREFIX)?.strip_prefix('/')?;
    match rest.split('/').collect::<Vec<_>>().as_slice() {
        ["plugins", "install"] => Some(Op::Upload { bytes: Vec::new() }),
        ["plugins", "store", "refresh"] => Some(Op::Refresh),
        ["plugins", id, "update"] => Some(Op::Update {
            id: (*id).to_string(),
        }),
        ["plugins", id, "uninstall"] => Some(Op::Uninstall {
            id: (*id).to_string(),
        }),
        _ => None,
    }
}

/// The reply of a recipe route after the gate (spec 042 R2.4, R3): the ticket under the lock, 405
/// for another method, 413, 415 or 400 for an install's body. `None` for any other path.
fn recipe_job_reply(home: &Home, request: &Request, now: u64) -> Option<Reply> {
    let shape = recipe_job_path(request.path)?;
    if request.method != "POST" {
        return Some(Reply::Whole(method_not_allowed()));
    }
    let op = match shape {
        Op::Upload { .. } => {
            if request.body.len() > MAX_BODY_BYTES {
                return Some(Reply::Whole(error(413, "Body too large")));
            }
            if octet_stream_content_type(request.content_type) {
                Op::Upload {
                    bytes: request.body.to_vec(),
                }
            } else if json_content_type(request.content_type) {
                if let Some(refusal) = depth_refusal(request) {
                    return Some(Reply::Whole(refusal));
                }
                // Sowel's body: `{repo, confirmed?, expectedSha256?}`; the last two are ignored.
                let repo = serde_json::from_slice::<Value>(request.body)
                    .ok()
                    .and_then(|body| {
                        body.get("repo")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .map(str::to_string)
                    });
                match repo {
                    Some(repo) if crate::recipes::install::catalogue::repo_format(&repo) => {
                        Op::Install { repo }
                    }
                    _ => {
                        return Some(Reply::Whole(error(
                            400,
                            "Invalid 'repo' field (expected owner/repo)",
                        )));
                    }
                }
            } else {
                return Some(Reply::Whole(error(415, "Unsupported Media Type")));
            }
        }
        other => other,
    };
    #[cfg(feature = "script-recipes")]
    {
        let refresh = op == Op::Refresh;
        Some(match home.recipe_ticket(op, now) {
            Ok(ticket) if refresh => Reply::CatalogueRefresh(ticket),
            Ok(ticket) => Reply::RecipeJob(ticket),
            Err(e) => Reply::Whole(failure(&e)),
        })
    }
    #[cfg(not(feature = "script-recipes"))]
    {
        let _ = (home, op, now);
        Some(Reply::Whole(error(501, "Script recipes are not built in")))
    }
}

/// What the plain handlers answer to the backup routes: they cannot stream.
const BACKUPS_NEED_STREAMING: &str = "Backups need the streaming handler";

/// True when the body is declared `application/octet-stream` (parameters allowed).
fn octet_stream_content_type(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        v.split(';')
            .next()
            .is_some_and(|t| t.trim().eq_ignore_ascii_case(crate::update::CONTENT_TYPE))
    })
}

/// What the plain `handle` answers to an order: it cannot wait for the radio, so it does not
/// queue the order.
const ORDERS_NEED_STREAMING: &str = "Orders need the streaming handler";

/// True when the body of a POST or PUT is declared as JSON (`application/json`, parameters such
/// as `charset` allowed), the only type Fastify's JSON parser takes. A request of another type
/// cannot come from a cross-origin "simple" form POST.
pub(crate) fn json_content_type(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        v.split(';')
            .next()
            .is_some_and(|t| t.trim().eq_ignore_ascii_case("application/json"))
    })
}

/// The refusal of a body that is too long (413) or, for a POST or a PUT, not declared JSON (415):
/// every POST and PUT of the API takes a JSON body (the only routes without one are GET and
/// DELETE).
fn body_refusal(request: &Request) -> Option<Response> {
    if request.body.len() > MAX_BODY_BYTES {
        return Some(error(413, "Body too large"));
    }
    if matches!(request.method, "POST" | "PUT") && !json_content_type(request.content_type) {
        return Some(error(415, "Unsupported Media Type"));
    }
    depth_refusal(request)
}

/// The deepest nesting of arrays and objects a JSON body may have (found while building spec 099).
/// Sowel's real bodies nest at most 9 levels (a recipe's params at their limit of 8, plus the
/// `{"params": ...}` envelope; the others are shallower); 16 leaves a margin of 7 levels. The
/// parser (serde_json) recurses once per level, on the stack of the thread that serves the request
/// (about 0.5 KB a level in the router): a limit keeps that stack bounded, a body of 32 KB nested
/// 127 levels no longer reaches the parser.
pub const MAX_JSON_DEPTH: usize = 16;

/// True when `body` nests `[` or `{` deeper than `MAX_JSON_DEPTH`: one pass over the bytes, no
/// allocation, brackets inside a string (and its escapes) not counted. Not a validator: a body
/// that is not JSON is the parser's 400 to give.
pub(crate) fn json_too_deep(body: &[u8]) -> bool {
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for &byte in body {
        if in_string {
            match (escaped, byte) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'[' | b'{' => {
                depth += 1;
                if depth > MAX_JSON_DEPTH {
                    return true;
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    false
}

/// The 400 of a body nested beyond `MAX_JSON_DEPTH`, before any parse. Whatever the method and
/// the declared content type: a PATCH, or a body sent as `text/plain`, still reaches serde_json.
/// Called only where a JSON body is read; the binary bodies (update, backup restore, recipe
/// upload) never pass through it.
pub(crate) fn depth_refusal(request: &Request) -> Option<Response> {
    json_too_deep(request.body).then(|| error(400, "JSON nested too deeply"))
}

fn dispatch(
    home: &mut Home,
    request: &Request,
    now: u64,
    random: Random,
    streaming: bool,
) -> Reply {
    if matches!(request.reach, Reach::Setup { .. }) {
        return Reply::Whole(error(403, "Wi-Fi setup only"));
    }
    if !host_allowed(request.host, request.port, request.reach) {
        return Reply::Whole(error(403, "Forbidden host"));
    }
    // The interface's files come before the API's checks: they take no body and no JSON.
    if let Some(reply) = static_files::route(request) {
        return reply;
    }
    if let Some(refusal) = safe_mode_refusal(home, request) {
        return Reply::Whole(refusal);
    }
    // The update route is the streaming handler's: refused here, before the size and JSON checks.
    if is_update_request(request.method, request.path) {
        return Reply::Whole(error(501, UPDATES_NEED_STREAMING));
    }
    if is_version_check_path(request.path) {
        return Reply::Whole(if request.method == "POST" {
            error(501, UPDATES_NEED_STREAMING)
        } else {
            method_not_allowed()
        });
    }
    if is_restart_path(request.path) {
        return Reply::Whole(if request.method == "POST" {
            error(501, RESTARTS_NEED_STREAMING)
        } else {
            method_not_allowed()
        });
    }
    if recipe_job_path(request.path).is_some() {
        return Reply::Whole(if request.method == "POST" {
            error(501, RECIPES_NEED_STREAMING)
        } else {
            method_not_allowed()
        });
    }
    if is_backup_path(request.path) && matches!(request.method, "GET" | "POST") {
        return Reply::Whole(error(501, BACKUPS_NEED_STREAMING));
    }
    if let Some(refusal) = body_refusal(request) {
        return Reply::Whole(refusal);
    }
    let (path, query) = match request.path.split_once('?') {
        Some((path, query)) => (path, query),
        None => (request.path, ""),
    };
    let path = path.split('#').next().unwrap_or("");
    let Some(rest) = path
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return Reply::Whole(error(404, "Not found"));
    };
    let segments: Vec<&str> = rest.split('/').collect();
    // The clock may have been set since the radio loop's last turn: the devices' dates move
    // first (D45), so a device heard during the wait is not seen offline.
    home.observe_wall(now);
    // Silence alone can turn a device offline: the aggregation follows.
    if home.devices.refresh_status(now) {
        home.recompute(now);
    }
    if request.method == "GET" {
        match segments.as_slice() {
            ["devices"] => return Reply::List(ListCursor::devices(home, now)),
            ["equipments"] => {
                return Reply::List(ListCursor::equipments(
                    home,
                    equipments::type_filter(query),
                    now,
                ));
            }
            ["recipe-instances"] => return Reply::List(ListCursor::recipe_instances(home)),
            _ => {}
        }
    }
    if let ["equipments", id, "orders", alias] = segments.as_slice() {
        if request.method == "POST" {
            return orders::route(home, id, alias, request.body, now, streaming);
        }
        return Reply::Whole(method_not_allowed());
    }
    if let ["zones", id, "orders", key] = segments.as_slice() {
        if request.method == "POST" {
            return orders::zone_route(home, id, key, request.body, streaming);
        }
        return Reply::Whole(method_not_allowed());
    }
    if segments.first() == Some(&"history") {
        // Past the gate (or the plain handler, which has none): the caller is inside. The reads
        // of the ring run with the lock let go (a ticket).
        return history::route(home, &segments, request, query, now);
    }
    let response = match segments.first().copied() {
        Some("devices") => devices::route(home, &segments, request, now),
        Some("zones") => zones::route(home, &segments, request, now, random),
        Some("modes") => modes::route(home, &segments, request, now, random),
        Some("dashboard") => dashboard::route(home, &segments, request, now, random),
        Some("equipments") => equipments::route(home, &segments, request, now, random),
        Some("integrations") => pairing::route(home, &segments, request),
        Some("recipes" | "recipe-instances") => {
            // A write of an instance is the recipes' task's (spec 099): a ticket, run with no lock.
            if let Some(reply) = recipes::write(&segments, request, random, home) {
                return reply;
            }
            recipes::route(home, &segments, request)
        }
        Some("plugins") => recipes::plugins(home, &segments, request),
        Some("backup") if segments.len() == 1 => method_not_allowed(),
        Some("settings") => settings::route(home, &segments, request),
        Some("auth") => auth::route(
            &mut auth::Access::Direct(home),
            &segments,
            request,
            now,
            random,
        ),
        Some("system") => system::route(home, &segments, request, now, random),
        // The plain handler has no gate and no session: it acts as the first account.
        Some("users" | "me") => users::route(
            &mut auth::Access::Direct(home),
            None,
            &segments,
            request,
            now,
            random,
        ),
        Some("health") if segments.len() == 1 => health::answer(home, request.method, true),
        _ => error(404, "Not found"),
    };
    if request.method != "GET" && response.status < 300 {
        home.recompute(now);
    }
    Reply::Whole(response)
}
