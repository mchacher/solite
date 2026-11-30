//! The test hook of the thread watch (spec 081 R6): `POST /api/v1/test/hang/<thread>`, compiled
//! only with the feature `watch-hooks` (this file needs it). The route without the feature is
//! tested in `supervisor_api.rs`.

mod support;

use std::sync::{Arc, Mutex};

use serde_json::json;
use solite_core::api::{Reach, Reply, Request, handle_guarded};
use solite_core::auth::{Account, AlwaysConfirmed, Language, PasswordHash};
use solite_core::devices::Id;
use solite_core::home::Home;
use solite_core::supervisor::{Mode, Status, Watched};
use support::{HOST, PORT, SharedFiles, T0, counter};

const PASSWORD: &str = "correct horse battery";

struct Server {
    home: Mutex<Home>,
    random: Mutex<support::Random>,
}

impl Server {
    fn new() -> Server {
        let mut home = Home::new(T0);
        home.set_presence(AlwaysConfirmed);
        home.load_auth(Some(Account {
            id: Id::parse("11111111-1111-4111-8111-111111111111").unwrap(),
            username: "admin".into(),
            display_name: "Owner".into(),
            language: Language::En,
            created_at: T0,
            password: PasswordHash::new(PASSWORD, [7; 16]),
        }));
        home.set_impact_storage(Arc::new(SharedFiles::default()));
        Server {
            home: Mutex::new(home),
            random: Mutex::new(counter()),
        }
    }

    fn send(&self, method: &str, path: &str, token: Option<&str>, body: &str) -> Reply {
        let header = token.map(|t| format!("Bearer {t}"));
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
                authorization: header.as_deref(),
                content_length: Some(body.len() as u64),
                body: body.as_bytes(),
            },
            T0,
            &mut random,
        )
    }

    fn token(&self, username: &str) -> String {
        let body = json!({"username": username, "password": PASSWORD}).to_string();
        match self.send("POST", "/api/v1/auth/login", None, &body) {
            Reply::Whole(r) => {
                let v: serde_json::Value = serde_json::from_str(&r.body.unwrap()).unwrap();
                v["accessToken"].as_str().expect("a login").to_string()
            }
            other => panic!("{other:?}"),
        }
    }
}

fn status_of(reply: Reply) -> u16 {
    match reply {
        Reply::Whole(r) => r.status,
        other => panic!("not a whole answer: {other:?}"),
    }
}

const HANG: &str = "/api/v1/test/hang/";

#[test]
fn an_admin_hangs_a_known_thread_and_gets_the_reply_for_the_caller_to_act_on() {
    let server = Server::new();
    let token = server.token("admin");
    for thread in Watched::ALL {
        let path = format!("{HANG}{}", thread.name());
        match server.send("POST", &path, Some(&token), "") {
            Reply::Hang(got) => assert_eq!(got, thread),
            other => panic!("{path}: {other:?}"),
        }
    }
}

#[test]
fn an_unknown_thread_is_404_a_get_is_405_and_no_token_is_401() {
    let server = Server::new();
    let token = server.token("admin");
    let path = format!("{HANG}ota");
    assert_eq!(status_of(server.send("POST", &path, Some(&token), "")), 404);
    let path = format!("{HANG}script");
    assert_eq!(status_of(server.send("GET", &path, Some(&token), "")), 405);
    assert_eq!(status_of(server.send("POST", &path, None, "")), 401);
}

#[test]
fn a_standard_user_is_refused_with_403() {
    let server = Server::new();
    let admin = server.token("admin");
    let body = json!({"username": "lea", "password": PASSWORD, "displayName": "Lea",
                      "role": "standard"})
    .to_string();
    assert_eq!(
        status_of(server.send("POST", "/api/v1/users", Some(&admin), &body)),
        201
    );
    let lea = server.token("lea");
    let path = format!("{HANG}script");
    assert_eq!(status_of(server.send("POST", &path, Some(&lea), "")), 403);
}

#[test]
fn the_hook_works_in_safe_mode_too() {
    let server = Server::new();
    let token = server.token("admin");
    server.home.lock().unwrap().set_supervision(Status {
        mode: Mode::Safe,
        boot_cause: "panic",
        last_incident: Some("panic"),
        restarts_last_hour: 3,
        restarts_last_day: 3,
    });
    let path = format!("{HANG}workers");
    assert!(matches!(
        server.send("POST", &path, Some(&token), ""),
        Reply::Hang(Watched::Workers)
    ));
}
