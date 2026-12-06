//! The link with Sowel (spec 064, D91), Solite's own routes under `/system/sowel`:
//! `GET` says whether the box is attached, `DELETE` detaches it (the token is revoked),
//! `POST /pairing-code` gives the admin a code to type in Sowel, and `POST /pair` (public, rate
//! limited apart from the login) is what Sowel posts to get its token. Sowel's token detaches
//! through `DELETE` as well (the gate's extra arm, spec 100, D125).

use serde::Serialize;

use super::auth::empty_body;
use super::input::{self, Fields};
use super::{Request, Response, error, failure, json, method_not_allowed, no_content};
use crate::devices::{Random, iso, iso_option};
use crate::failure::Outcome;
use crate::home::Home;

/// True for the one route of this module that needs no session: the pairing itself.
pub(super) fn is_public(segments: &[&str]) -> bool {
    matches!(segments, ["system", "sowel", "pair"])
}

/// The link, as `GET /system/sowel` answers it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Status<'a> {
    attached: bool,
    name: Option<&'a str>,
    url: Option<&'a str>,
    #[serde(with = "iso_option")]
    attached_at: Option<u64>,
    /// `http://<IPv4>[:port]` of the box on the home network, read on the request's own
    /// connection (spec 103, R1); `None` off the home network.
    box_address: Option<String>,
    /// `solite-<6 hex>.local`, the box's mDNS name; `None` off the home network.
    box_name: Option<String>,
    /// Attached and a client opened with Sowel's token is in the live hub (spec 103, R2).
    connected: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CodeAnswer<'a> {
    code: &'a str,
    #[serde(with = "iso")]
    expires_at: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Paired<'a> {
    token: String,
    /// The box's own name on the network (`solite-<6 hex>`), or `solite` on the Mac.
    name: &'a str,
    version: &'static str,
}

pub fn route(
    home: &mut Home,
    segments: &[&str],
    request: &Request,
    now: u64,
    random: Random,
) -> Response {
    match (segments, request.method) {
        (["system", "sowel"], "GET") => status(home, request),
        (["system", "sowel"], "DELETE") => detach(home, request.body),
        (["system", "sowel", "pairing-code"], "POST") => ask_code(home, request.body, now, random),
        (["system", "sowel", "pair"], "POST") => pair(home, request, now, random),
        (["system", "sowel"] | ["system", "sowel", "pairing-code" | "pair"], _) => {
            method_not_allowed()
        }
        _ => error(404, "Not found"),
    }
}

fn status(home: &Home, request: &Request) -> Response {
    let link = home.sowel_link();
    let (box_address, box_name) = match request.reach {
        super::Reach::Lan { name, address } => (
            address.map(|ip| match request.port {
                80 => format!("http://{ip}"),
                port => format!("http://{ip}:{port}"),
            }),
            Some(format!("{name}.local")),
        ),
        super::Reach::Loopback | super::Reach::Setup { .. } => (None, None),
    };
    json(
        200,
        &Status {
            attached: link.is_some(),
            name: link.map(|l| l.name.as_str()),
            url: link.and_then(|l| l.url.as_deref()),
            attached_at: link.map(|l| l.attached_at),
            box_address,
            box_name,
            connected: link.is_some() && home.live().sowel_connected(),
        },
    )
}

fn detach(home: &mut Home, body: &[u8]) -> Response {
    if let Err(e) = empty_body(body) {
        return failure(&e);
    }
    if home.detach_sowel() {
        no_content()
    } else {
        error(404, "Not attached to Sowel")
    }
}

fn ask_code(home: &mut Home, body: &[u8], now: u64, random: Random) -> Response {
    if let Err(e) = empty_body(body) {
        return failure(&e);
    }
    home.observe_wall(now);
    match home.new_pairing_code(now, random) {
        Ok(code) => json(
            201,
            &CodeAnswer {
                code: code.code(),
                expires_at: code.expires_at(),
            },
        ),
        Err(e) => failure(&e),
    }
}

/// The body of the pairing: the code, Sowel's name, and optionally its address.
fn read_pair(fields: &Fields) -> Outcome<(String, String, Option<String>)> {
    input::refuse_unknown(fields, &["code", "name", "url"])?;
    let required =
        |field: &str| input::string(fields, field)?.ok_or_else(|| input::missing_field(field));
    Ok((
        required("code")?,
        required("name")?,
        input::string(fields, "url")?,
    ))
}

fn pair(home: &mut Home, request: &Request, now: u64, random: Random) -> Response {
    home.observe_wall(now);
    let body = input::object(request.body).and_then(|fields| read_pair(&fields));
    let (code, name, url) = match body {
        Ok(fields) => fields,
        Err(e) => return failure(&e),
    };
    if home.setup_required() {
        return error(403, "Setup required");
    }
    if !home.allow_code_attempt(now) {
        return error(429, "Rate limit exceeded, retry in 1 minute");
    }
    match home.pair_sowel(&code, &name, url.as_deref(), now, random) {
        Ok(token) => {
            let box_name = match request.reach {
                super::Reach::Lan { name, .. } | super::Reach::Setup { name } => name,
                super::Reach::Loopback => "solite",
            };
            json(
                201,
                &Paired {
                    token,
                    name: box_name,
                    version: crate::VERSION,
                },
            )
        }
        Err(e) => failure(&e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Reach;

    /// The hotspot never reaches this route, but the function still answers nothing about the
    /// home network for it (spec 103, edge cases).
    #[test]
    fn a_setup_request_has_no_address_and_no_name() {
        let home = Home::new(1_795_252_323_120);
        let request = Request {
            method: "GET",
            path: "/api/v1/system/sowel",
            host: Some("172.31.255.1"),
            port: 80,
            reach: Reach::Setup {
                name: "solite-a1b2c3",
            },
            content_type: None,
            authorization: None,
            content_length: None,
            body: b"",
        };
        let response = status(&home, &request);
        let value: serde_json::Value =
            serde_json::from_str(response.body.as_deref().unwrap()).unwrap();
        assert_eq!(value["boxAddress"], serde_json::Value::Null);
        assert_eq!(value["boxName"], serde_json::Value::Null);
        assert_eq!(value["connected"], false);
    }
}
