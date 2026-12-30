//! `GET /api/v1/health` (spec 065): Sowel's two answers, anonymous and with a token, behind the
//! gate's exception; and the route's place in the contract.

mod support;

use std::sync::Mutex;

use serde_json::{Value, json};
use solite_core::api::{ROUTES, Reach, Reply, Request, handle_guarded};
use solite_core::auth::{Account, Language, PasswordHash};
use solite_core::devices::{Devices, Id};
use solite_core::home::Home;
use solite_core::supervisor::{Mode, Status};
use support::{HOST, PORT, T0, counter, eui};

const HEALTH: &str = "/api/v1/health";

struct Server {
    home: Mutex<Home>,
    random: Mutex<support::Random>,
    token: String,
}

impl Server {
    /// A home with an account and two devices, logged in; `account` false: no account yet.
    fn new(account: bool) -> Server {
        let mut random = counter();
        let mut devices = Devices::new();
        for last in [1, 2] {
            devices
                .identified(eui(last), Some("eWeLink"), Some("TH01"), T0, &mut random)
                .unwrap();
        }
        let mut home = Home::from_devices(devices, T0);
        if account {
            home.load_auth(Some(Account {
                id: Id::parse("11111111-1111-4111-8111-111111111111").unwrap(),
                username: "admin".into(),
                display_name: "Owner".into(),
                language: Language::En,
                created_at: T0,
                password: PasswordHash::new("correct horse battery", [7; 16]),
            }));
        }
        let mut server = Server {
            home: Mutex::new(home),
            random: Mutex::new(counter()),
            token: String::new(),
        };
        if account {
            let body = br#"{"username":"admin","password":"correct horse battery"}"#;
            let (status, login) = whole(server.send("POST", "/api/v1/auth/login", None, body));
            assert_eq!(status, 200, "{login}");
            server.token = login["accessToken"].as_str().unwrap().to_string();
        }
        server
    }

    fn send(&self, method: &str, path: &str, authorization: Option<&str>, body: &[u8]) -> Reply {
        self.send_at(T0, method, path, authorization, body)
    }

    fn send_at(
        &self,
        now: u64,
        method: &str,
        path: &str,
        authorization: Option<&str>,
        body: &[u8],
    ) -> Reply {
        let mut random = |buffer: &mut [u8]| (self.random.lock().unwrap())(buffer);
        handle_guarded(
            &self.home,
            &Request {
                method,
                path,
                host: Some(HOST),
                port: PORT,
                reach: Reach::Loopback,
                content_type: Some("application/json"),
                authorization,
                content_length: Some(body.len() as u64),
                body,
            },
            now,
            &mut random,
        )
    }

    fn health(&self, authorization: Option<&str>) -> (u16, Value) {
        whole(self.send("GET", HEALTH, authorization, b""))
    }

    fn bearer(&self) -> String {
        format!("Bearer {}", self.token)
    }
}

fn whole(reply: Reply) -> (u16, Value) {
    match reply {
        Reply::Whole(response) => (
            response.status,
            response
                .body
                .map_or(Value::Null, |t| serde_json::from_str(&t).unwrap()),
        ),
        other => panic!("not a whole answer: {other:?}"),
    }
}

fn liveness_only(body: &Value) {
    let object = body.as_object().unwrap();
    let keys: Vec<&str> = object.keys().map(String::as_str).collect();
    assert_eq!(keys, ["status", "uptime"], "{body}");
    assert_eq!(body["status"], "ok");
    assert!(body["uptime"]["ms"].is_u64());
    assert!(body["uptime"]["human"].as_str().unwrap().ends_with('s'));
}

#[test]
fn without_a_token_the_health_is_liveness_only() {
    let server = Server::new(true);
    let (status, body) = server.health(None);
    assert_eq!(status, 200);
    liveness_only(&body);
}

#[test]
fn a_bad_or_expired_token_gets_the_anonymous_answer_never_a_401() {
    let server = Server::new(true);
    for header in ["Bearer nope", "Bearer ", "Basic abc", "garbage"] {
        let (status, body) = server.health(Some(header));
        assert_eq!(status, 200, "{header}");
        liveness_only(&body);
    }
}

#[test]
fn before_the_setup_the_health_still_answers_200_liveness_only() {
    let server = Server::new(false);
    let (status, body) = server.health(Some("Bearer whatever"));
    assert_eq!(status, 200);
    liveness_only(&body);
}

#[test]
fn with_a_token_the_health_adds_the_integration_the_device_counts_and_the_version() {
    let server = Server::new(true);
    let (status, body) = server.health(Some(&server.bearer()));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "ok");
    assert_eq!(
        body["integrations"],
        json!({"solite": {"status": "connected"}})
    );
    assert_eq!(
        body["devices"],
        json!({"total": 2, "online": 2, "offline": 0, "unknown": 0})
    );
    assert_eq!(body["version"], solite_core::VERSION);
    assert_eq!(body["mode"], "normal");
    let keys: Vec<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    // The order of keys is not part of JSON; the set is Sowel's.
    assert_eq!(
        keys,
        [
            "devices",
            "integrations",
            "mode",
            "status",
            "uptime",
            "version"
        ]
    );
}

#[test]
fn while_the_clock_is_not_set_the_health_says_so_to_a_signed_in_caller_only() {
    let server = Server::new(true);
    let (_, body) = server.health(Some(&server.bearer()));
    assert!(body.get("clockSet").is_none(), "{body}");
    // The box before any time server answered: 1970. The token is opened then.
    let body = br#"{"username":"admin","password":"correct horse battery"}"#;
    let (status, login) = whole(server.send_at(1000, "POST", "/api/v1/auth/login", None, body));
    assert_eq!(status, 200, "{login}");
    let bearer = format!("Bearer {}", login["accessToken"].as_str().unwrap());
    let (_, body) = whole(server.send_at(2000, "GET", HEALTH, Some(&bearer), b""));
    assert_eq!(body["clockSet"], false, "{body}");
    let (_, body) = whole(server.send_at(2000, "GET", HEALTH, None, b""));
    liveness_only(&body);
}

#[test]
fn in_safe_mode_the_integration_is_in_error_and_the_route_still_answers() {
    let server = Server::new(true);
    server.home.lock().unwrap().set_supervision(Status {
        mode: Mode::Safe,
        boot_cause: "panic",
        last_incident: Some("panic"),
        restarts_last_hour: 3,
        restarts_last_day: 3,
    });
    let (status, body) = server.health(Some(&server.bearer()));
    assert_eq!(status, 200);
    assert_eq!(body["integrations"]["solite"]["status"], "error");
    // Solite's own field (D129): Sowel sees the safe mode before an order fails.
    assert_eq!(body["mode"], "safe");
    // A stranger still learns nothing of it: no version, no mode.
    let (status, body) = server.health(None);
    assert_eq!(status, 200);
    liveness_only(&body);
    let (status, body) = server.health(Some("Bearer nope"));
    assert_eq!(status, 200);
    liveness_only(&body);
}

#[test]
fn another_method_is_405_and_the_route_is_listed() {
    let server = Server::new(true);
    for method in ["POST", "PUT", "DELETE"] {
        let (status, _) = whole(server.send(method, HEALTH, None, b"{}"));
        assert_eq!(status, 405, "{method}");
    }
    assert!(ROUTES.contains(&("GET", HEALTH)));
}

#[test]
fn the_uptime_text_is_sowels() {
    use solite_core::api::format_uptime;
    assert_eq!(format_uptime(5_000), "5s");
    assert_eq!(format_uptime(125_000), "2m 5s");
    assert_eq!(format_uptime(3_725_000), "1h 2m");
    assert_eq!(format_uptime(10_212_688), "2h 50m");
    assert_eq!(format_uptime(90_000_000), "1d 1h 0m");
}
