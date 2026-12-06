//! What the hotspot serves (spec 101, R3): the Wi-Fi page and its files, a redirect to it for any
//! other page, three routes, and a refusal for everything else. Takes only the portal's lock,
//! never the home's.

use std::net::Ipv4Addr;
use std::sync::Mutex;

use serde_json::json;

use super::{AP_ADDRESS, JoinRefusal, MAX_BODY_BYTES, Portal};
use crate::api::{
    self, Reach, Reply, Request, Response, error, input, json_content_type, static_files,
};
use crate::devices::lock;
use crate::network::{WifiRefusal, WifiSettings, wifi_settings_from};

/// The routes of the hotspot, as `api::ROUTES` lists the home's: Solite's own (deviation D127),
/// served only in the setup reach and answering 404 elsewhere.
pub const ROUTES: &[(&str, &str)] = &[
    ("GET", "/api/v1/system/wifi"),
    ("GET", "/api/v1/system/wifi/networks"),
    ("POST", "/api/v1/system/wifi"),
];

const STATUS: &str = "/api/v1/system/wifi";
const NETWORKS: &str = "/api/v1/system/wifi/networks";
const SETUP_ONLY: &str = "Wi-Fi setup only";
/// The page the phone is sent to when it asks for a host that is not the box's.
const PAGE: &str = "/wifi.html";

/// The names the hotspot's own host can have besides the box's name (as `Reach::Lan`'s rule).
const NAME_SUFFIXES: [&str; 4] = [".local", ".lan", ".home", ".home.arpa"];

/// What the setup reach answers: a redirect (the only answer with a header the core cannot
/// express as a `Response`), or a `Reply` as the home's router gives.
// A value matched at once by its caller: a box around the `Reply` would only add an allocation.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum SetupReply {
    /// 302 with this `Location` and an empty body.
    Redirect(String),
    Reply(Reply),
}

fn whole(response: Response) -> SetupReply {
    SetupReply::Reply(Reply::Whole(response))
}

/// True when the `Host` header names the box: the hotspot's address, the box's name with or
/// without a suffix, the loopback (the Mac host's simulation), the port, when given, being the
/// server's. Only decides redirect or serve: the redirect's target never comes from it.
fn own_host(host: &str, name: &str, port: u16) -> bool {
    let host = host.trim().to_ascii_lowercase();
    let (name_part, given) = match host.split_once(':') {
        Some((name_part, given)) => (name_part, Some(given)),
        None => (host.as_str(), None),
    };
    if given.is_some_and(|given| given.parse::<u16>().ok() != Some(port)) {
        return false;
    }
    let name = name.to_ascii_lowercase();
    name_part == Ipv4Addr::from(AP_ADDRESS).to_string()
        || name_part == "127.0.0.1"
        || name_part == "localhost"
        || (!name.is_empty()
            && (name_part == name
                || NAME_SUFFIXES
                    .iter()
                    .any(|suffix| name_part.strip_suffix(suffix) == Some(name.as_str()))))
}

/// Answers a request of the setup reach.
pub fn handle(portal: &Mutex<Portal>, request: &Request, now: u64) -> SetupReply {
    let path = request.path.split(['?', '#']).next().unwrap_or("");
    if path == "/api/v1" || path.starts_with("/api/v1/") {
        return whole(api_route(portal, request, path, now));
    }
    let name = match request.reach {
        Reach::Setup { name } | Reach::Lan { name, .. } => name,
        Reach::Loopback => "",
    };
    // The redirect always goes to the portal's own address, whatever the `Host` says.
    let page = format!("http://{}{PAGE}", lock(portal).page_address());
    // No `Host` is taken as the box's own.
    let own = request
        .host
        .is_none_or(|host| own_host(host, name, request.port));
    if !own {
        return if request.method == "GET" {
            SetupReply::Redirect(page)
        } else {
            whole(error(403, SETUP_ONLY))
        };
    }
    if path == "/" || path == "/index.html" {
        return if request.method == "GET" {
            SetupReply::Redirect(page)
        } else {
            whole(api::method_not_allowed())
        };
    }
    match static_files::route(request) {
        Some(reply) => SetupReply::Reply(reply),
        None => whole(error(404, "Not found")),
    }
}

fn api_route(portal: &Mutex<Portal>, request: &Request, path: &str, now: u64) -> Response {
    match (request.method, path) {
        ("GET", STATUS) => status_response(&lock(portal), now),
        ("GET", NETWORKS) => {
            let refresh = request
                .path
                .split_once('?')
                .is_some_and(|(_, query)| query.split('&').any(|part| part == "refresh=true"));
            let mut guard = lock(portal);
            if refresh {
                guard.request_scan(now);
            }
            let (networks, scanning) = guard.networks();
            api::json(200, &json!({ "networks": networks, "scanning": scanning }))
        }
        ("POST", STATUS) => join(portal, request, now),
        _ => error(403, SETUP_ONLY),
    }
}

fn status_response(portal: &Portal, now: u64) -> Response {
    match portal.status(now) {
        Some(status) => api::json(200, &status),
        None => error(404, "Not found"),
    }
}

fn join(portal: &Mutex<Portal>, request: &Request, now: u64) -> Response {
    if request.body.len() > MAX_BODY_BYTES {
        return error(413, "Body too large");
    }
    if !json_content_type(request.content_type) {
        return error(415, "Unsupported Media Type");
    }
    if too_deep(request.body) {
        return error(400, "Invalid JSON");
    }
    let settings = match read_body(request.body) {
        Ok(settings) => settings,
        Err(refusal) => return api::failure(&refusal),
    };
    let mut guard = lock(portal);
    match guard.request_join(settings, now) {
        Ok(()) => {
            let mut response = status_response(&guard, now);
            if response.status == 200 {
                response.status = 202;
            }
            response
        }
        Err(JoinRefusal::InProgress) => error(409, "Join in progress"),
        Err(JoinRefusal::AlreadyJoined) => error(409, "Already joined"),
        Err(JoinRefusal::NotOpen) => error(404, "Not found"),
    }
}

/// The body `{"ssid", "password"}` checked as the console's `wifi-set` is.
fn read_body(body: &[u8]) -> Result<WifiSettings, crate::failure::Failure> {
    let fields = input::object(body)?;
    input::refuse_unknown(&fields, &["ssid", "password"])?;
    let ssid = input::string(&fields, "ssid")?.ok_or_else(|| input::missing_field("ssid"))?;
    let password =
        input::string(&fields, "password")?.ok_or_else(|| input::missing_field("password"))?;
    wifi_settings_from(ssid, password).map_err(|refusal| match refusal {
        WifiRefusal::InvalidSsid => input::invalid_field("ssid"),
        _ => input::invalid_field("password"),
    })
}

/// The deepest nesting of `[` and `{` outside strings reaches this: the valid body has one level.
const MAX_DEPTH: usize = 4;

/// True when the body nests deeper than `MAX_DEPTH`, checked before it is parsed: the hotspot's
/// requests run on the server's small stack, which a deep parse could overflow.
fn too_deep(body: &[u8]) -> bool {
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for byte in body {
        if in_string {
            match (escaped, byte) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_string = false,
                _ => {}
            }
        } else {
            match byte {
                b'"' => in_string = true,
                b'[' | b'{' => {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return true;
                    }
                }
                b']' | b'}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    false
}
