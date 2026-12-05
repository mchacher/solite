//! The JSON depth guard (found while building spec 099): a body nested beyond `MAX_JSON_DEPTH` is 400 before any
//! parse, on every route that reads a JSON body: the public routes, the accounts', the recipe
//! jobs' and the general dispatch. Called through `handle_guarded`, as the host does.

mod support;

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use solite_core::api::{MAX_JSON_DEPTH, Reach, Reply, Request, handle_guarded};
use solite_core::auth::AlwaysConfirmed;
use solite_core::home::Home;
use support::{HOST, PORT, T0, counter};

const PASSWORD: &str = "correct horse battery";
const REFUSAL: &str = "JSON nested too deeply";

struct Server {
    home: Arc<Mutex<Home>>,
    token: String,
}

impl Server {
    fn new() -> Server {
        let mut home = Home::new(T0);
        home.set_presence(AlwaysConfirmed);
        let mut server = Server {
            home: Arc::new(Mutex::new(home)),
            token: String::new(),
        };
        let (status, body) = server.send(
            "POST",
            "/api/v1/auth/setup",
            false,
            &json!({"username": "admin", "password": PASSWORD, "displayName": "Owner"}).to_string(),
        );
        assert_eq!(status, 201, "{body}");
        server.token = body["accessToken"].as_str().unwrap().to_string();
        server
    }

    fn send(&self, method: &str, path: &str, auth: bool, body: &str) -> (u16, Value) {
        self.send_typed(method, path, auth, body, "application/json")
    }

    fn send_typed(
        &self,
        method: &str,
        path: &str,
        auth: bool,
        body: &str,
        content_type: &str,
    ) -> (u16, Value) {
        let header = format!("Bearer {}", self.token);
        let mut random = counter();
        let reply = handle_guarded(
            &self.home,
            &Request {
                method,
                path,
                host: Some(HOST),
                port: PORT,
                reach: Reach::Loopback,
                content_type: Some(content_type),
                authorization: auth.then_some(header.as_str()),
                content_length: None,
                body: body.as_bytes(),
            },
            T0,
            &mut *random,
        );
        match reply {
            Reply::Whole(response) => (
                response.status,
                response
                    .body
                    .map_or(Value::Null, |t| serde_json::from_str(&t).unwrap()),
            ),
            _ => (0, Value::Null),
        }
    }

    /// The error text of a request that is refused, `None` for another outcome.
    fn refusal(&self, method: &str, path: &str, auth: bool, body: &str) -> Option<String> {
        let (status, answer) = self.send(method, path, auth, body);
        (status == 400)
            .then(|| answer["error"].as_str().unwrap_or("").to_string())
            .filter(|text| text == REFUSAL)
    }
}

/// `depth` levels of arrays, with `inner` at the bottom.
fn nested(depth: usize, inner: &str) -> String {
    format!("{}{inner}{}", "[".repeat(depth), "]".repeat(depth))
}

/// The routes, one of each kind: (method, path, authorised).
const ROUTES: [(&str, &str, bool); 7] = [
    ("POST", "/api/v1/auth/login", false),
    ("POST", "/api/v1/system/sowel/pair", false),
    ("POST", "/api/v1/users", true),
    ("POST", "/api/v1/plugins/install", true),
    ("POST", "/api/v1/recipe-instances", true),
    ("POST", "/api/v1/zones", true),
    ("PUT", "/api/v1/settings", true),
];

#[test]
fn a_body_one_level_over_the_limit_is_400_before_any_parse_on_every_kind_of_route() {
    let server = Server::new();
    // Not even valid JSON past the brackets: a parse would answer with its own text.
    let body = format!("{}x", "[".repeat(MAX_JSON_DEPTH + 1));
    for (method, path, auth) in ROUTES {
        assert_eq!(
            server.refusal(method, path, auth, &body),
            Some(REFUSAL.to_string()),
            "{method} {path}"
        );
    }
}

#[test]
fn a_body_at_the_limit_is_not_refused_by_the_guard() {
    let server = Server::new();
    let body = nested(MAX_JSON_DEPTH, "1");
    for (method, path, auth) in ROUTES {
        assert_eq!(
            server.refusal(method, path, auth, &body),
            None,
            "{method} {path}"
        );
    }
}

#[test]
fn a_deep_body_inside_a_string_is_not_counted() {
    let server = Server::new();
    let deep = "[".repeat(12) + &"{".repeat(12) + r#"\"[[[["#;
    let body = format!(r#"{{"name": "{deep}"}}"#);
    let (status, answer) = server.send("POST", "/api/v1/zones", true, &body);
    assert_eq!(status, 201, "{answer}");
    // The same brackets outside a string are refused.
    assert_eq!(
        server.refusal("POST", "/api/v1/zones", true, &"[".repeat(200)),
        Some(REFUSAL.to_string())
    );
}

#[test]
fn a_body_that_closes_its_levels_may_nest_often_but_never_deeper_than_the_limit() {
    let server = Server::new();
    let wide = format!("[{}]", "[1],".repeat(500) + "[2]");
    assert_eq!(server.refusal("PUT", "/api/v1/settings", true, &wide), None);
    let again_deep = format!("[{}]", nested(MAX_JSON_DEPTH, "1"));
    assert_eq!(
        server.refusal("PUT", "/api/v1/settings", true, &again_deep),
        Some(REFUSAL.to_string())
    );
}

#[test]
fn a_get_without_a_body_is_untouched() {
    let server = Server::new();
    let (status, _) = server.send("GET", "/api/v1/zones", true, "");
    assert_eq!(status, 200);
}

#[test]
fn a_body_nested_127_levels_is_400_on_a_public_route_a_recipe_write_and_a_settings_write() {
    // 127 levels is serde_json's own limit: about 65 KB of stack in a parse, which overflowed the
    // thread that served the request on the box.
    let server = Server::new();
    let body = nested(127, "1");
    for (method, path, auth) in [
        ("POST", "/api/v1/auth/login", false),
        ("POST", "/api/v1/recipe-instances", true),
        ("PUT", "/api/v1/settings", true),
    ] {
        assert_eq!(
            server.refusal(method, path, auth, &body),
            Some(REFUSAL.to_string()),
            "{method} {path}"
        );
    }
}

#[test]
fn a_body_nested_127_levels_is_refused_whatever_the_method_and_the_declared_type() {
    let server = Server::new();
    let (status, widget) = server.send(
        "POST",
        "/api/v1/zones",
        true,
        &json!({"name": "Kitchen"}).to_string(),
    );
    assert_eq!(status, 201, "{widget}");
    let deep = nested(127, "1");
    for (method, path, auth) in [
        ("PATCH", "/api/v1/dashboard/widgets/some-id", true),
        ("POST", "/api/v1/auth/login", false),
        ("PUT", "/api/v1/settings", true),
    ] {
        for content_type in ["text/plain", "application/octet-stream", "application/json"] {
            let (status, answer) = server.send_typed(method, path, auth, &deep, content_type);
            let text = answer["error"].as_str().unwrap_or("");
            // 415 is the type refused first; either way no parse happened.
            assert!(
                (status == 400 && text == REFUSAL) || status == 415,
                "{method} {path} {content_type}: {status} {text}"
            );
            if method == "PATCH" {
                assert_eq!((status, text), (400, REFUSAL), "{content_type}");
            }
        }
    }
}

#[test]
fn a_string_ending_in_an_escaped_backslash_or_quote_does_not_hide_the_nesting_after_it() {
    let server = Server::new();
    let deep = nested(MAX_JSON_DEPTH + 1, "1");
    for text in [r#""a\\""#, r#""a\"""#, r#""\\\\""#] {
        let body = format!("[{text}, {deep}]");
        assert_eq!(
            server.refusal("PUT", "/api/v1/settings", true, &body),
            Some(REFUSAL.to_string()),
            "{body}"
        );
    }
}

#[test]
fn a_websocket_subscribe_nested_too_deeply_is_ignored_before_any_parse() {
    use solite_core::live::parse_subscribe;
    assert!(parse_subscribe(r#"{"type":"subscribe","topics":["system"]}"#).is_some());
    assert!(parse_subscribe(&"[".repeat(127)).is_none());
    let deep = nested(MAX_JSON_DEPTH, "1");
    let body = format!(r#"{{"type":"subscribe","topics":["system"],"x":{deep}}}"#);
    assert!(parse_subscribe(&body).is_none());
}
