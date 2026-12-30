//! The link with Sowel (spec 064, D91): the pairing code, the token Sowel gets, the attached
//! state in `auth.json`, the detach, and the rate limit of the code's attempts.

mod mem_storage;
mod support;
mod sync_storage;

use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex};

use mem_storage::MemStorage;
use serde_json::{Value, json};
use solite_core::api::{Reach, Reply, Request, handle_guarded};
use solite_core::auth::{
    Account, AlwaysConfirmed, CODE_TTL_MS, Language, MAX_ATTEMPTS, PasswordHash, SowelLink,
    link_file_json, parse_link_file, to_file_json,
};
use solite_core::devices::{Id, lock};
use solite_core::engine::{
    AUTH_FILE, DEFINITION_DELAY_MS, SOWEL_FILE, Saver, load_home, save_sowel_link,
};
use solite_core::home::Home;
use solite_core::live::session::handshake_refusal;
use solite_core::supervisor::{Mode, Status};
use support::{HOST, PORT, Random, Rig, T0, counter};
use sync_storage::SyncStorage;

const PASSWORD: &str = "correct horse battery";
const CODE: &str = "/api/v1/system/sowel/pairing-code";
const PAIR: &str = "/api/v1/system/sowel/pair";
const LINK: &str = "/api/v1/system/sowel";
const ADMIN_ONLY: &str = "Admin access required";
const GHOST: &str = "99999999-9999-4999-8999-999999999999";

struct Server {
    home: Arc<Mutex<Home>>,
    now: Cell<u64>,
    random: RefCell<Random>,
}

fn account() -> Account {
    Account {
        id: Id::parse("11111111-1111-4111-8111-111111111111").unwrap(),
        username: "admin".into(),
        display_name: "Owner".into(),
        language: Language::En,
        created_at: T0,
        password: PasswordHash::new(PASSWORD, [7; 16]),
    }
}

impl Server {
    fn with_home(mut home: Home) -> Server {
        home.set_presence(AlwaysConfirmed);
        Server {
            home: Arc::new(Mutex::new(home)),
            now: Cell::new(T0),
            random: RefCell::new(counter()),
        }
    }

    fn new() -> Server {
        let server = Server::with_home(Home::new(T0));
        lock(&server.home).load_auth(Some(account()));
        server
    }

    fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        ct: Option<&str>,
        body: &str,
    ) -> (u16, Value) {
        self.call_from(Reach::Loopback, PORT, HOST, method, path, token, ct, body)
    }

    #[allow(clippy::too_many_arguments)]
    fn call_from(
        &self,
        reach: Reach,
        port: u16,
        host: &str,
        method: &str,
        path: &str,
        token: Option<&str>,
        ct: Option<&str>,
        body: &str,
    ) -> (u16, Value) {
        let header = token.map(|t| format!("Bearer {t}"));
        let mut random = |buffer: &mut [u8]| (self.random.borrow_mut())(buffer);
        let reply = handle_guarded(
            &self.home,
            &Request {
                method,
                path,
                host: Some(host),
                port,
                reach,
                content_type: ct,
                authorization: header.as_deref(),
                content_length: None,
                body: body.as_bytes(),
            },
            self.now.get(),
            &mut random,
        );
        match reply {
            Reply::Whole(response) | Reply::StaticError(response) => (
                response.status,
                response
                    .body
                    .map_or(Value::Null, |t| serde_json::from_str(&t).unwrap()),
            ),
            Reply::List(mut cursor) => {
                let mut text = String::new();
                while let Some(chunk) = cursor.next_chunk(&lock(&self.home)).unwrap() {
                    text.push_str(&chunk);
                }
                (200, serde_json::from_str(&text).unwrap())
            }
            _ => (202, Value::Null),
        }
    }

    fn json(&self, method: &str, path: &str, token: Option<&str>, body: Value) -> (u16, Value) {
        self.call(
            method,
            path,
            token,
            Some("application/json"),
            &body.to_string(),
        )
    }

    fn get(&self, path: &str, token: Option<&str>) -> (u16, Value) {
        self.call("GET", path, token, None, "")
    }

    fn admin(&self) -> String {
        let (status, body) = self.json(
            "POST",
            "/api/v1/auth/login",
            None,
            json!({"username": "admin", "password": PASSWORD}),
        );
        assert_eq!(status, 200, "{body}");
        body["accessToken"].as_str().unwrap().to_string()
    }

    fn code(&self, admin: &str) -> String {
        let (status, body) = self.json("POST", CODE, Some(admin), json!({}));
        assert_eq!(status, 201, "{body}");
        body["code"].as_str().unwrap().to_string()
    }

    fn pair(&self, code: &str) -> (u16, Value) {
        self.json(
            "POST",
            PAIR,
            None,
            json!({"code": code, "name": "Sowel", "url": "http://sowel.local:3000"}),
        )
    }

    /// An attached server: the admin's token and Sowel's.
    fn attached() -> (Server, String, String) {
        let server = Server::new();
        let admin = server.admin();
        let code = server.code(&admin);
        let (status, body) = server.pair(&code);
        assert_eq!(status, 201, "{body}");
        let token = body["token"].as_str().unwrap().to_string();
        (server, admin, token)
    }
}

#[test]
fn the_admin_gets_a_six_digit_code_valid_five_minutes() {
    let server = Server::new();
    assert_eq!(server.json("POST", CODE, None, json!({})).0, 401);
    let admin = server.admin();
    let (status, body) = server.json("POST", CODE, Some(&admin), json!({}));
    assert_eq!(status, 201);
    let code = body["code"].as_str().unwrap();
    assert_eq!(code.len(), 6);
    assert!(code.bytes().all(|b| b.is_ascii_digit()), "{code}");
    assert!(body["expiresAt"].as_str().unwrap().ends_with('Z'));
    assert_eq!(
        server.json("POST", CODE, Some(&admin), json!({"x": 1})).0,
        400
    );
    assert_eq!(server.get(CODE, Some(&admin)).0, 405);
}

#[test]
fn a_new_code_replaces_the_old_one() {
    let server = Server::new();
    let admin = server.admin();
    let first = server.code(&admin);
    let second = server.code(&admin);
    assert_ne!(first, second);
    assert_eq!(server.pair(&first).0, 401);
    assert_eq!(server.pair(&second).0, 201);
}

#[test]
fn the_right_code_gives_a_token_that_opens_the_api_and_is_spent() {
    let server = Server::new();
    let admin = server.admin();
    let code = server.code(&admin);
    let (status, body) = server.pair(&code);
    assert_eq!(status, 201, "{body}");
    let token = body["token"].as_str().unwrap();
    assert!(token.starts_with("swl_") && token.len() == 68, "{token}");
    assert_eq!(body["name"], "solite");
    assert_eq!(body["version"], solite_core::VERSION);
    // Sowel's token reads, and is a standard session for writes (spec 100, D125).
    assert_eq!(server.get("/api/v1/zones", Some(token)).0, 200);
    let (status, body) = server.json(
        "POST",
        "/api/v1/zones",
        Some(token),
        json!({"name": "Annex"}),
    );
    assert_eq!((status, body["error"].as_str()), (403, Some(ADMIN_ONLY)));
    // The code is spent, and a wrong token is 401.
    assert_eq!(server.pair(&code).0, 409);
    assert_eq!(server.get("/api/v1/zones", Some("swl_00")).0, 401);
    // The box's own admin writes through the API.
    assert_eq!(
        server
            .json(
                "POST",
                "/api/v1/zones",
                Some(&admin),
                json!({"name": "Hall"})
            )
            .0,
        201
    );
}

#[test]
fn a_wrong_an_ended_or_no_code_is_the_same_401() {
    let server = Server::new();
    let admin = server.admin();
    assert_eq!(
        server.pair("123456"),
        (401, json!({"error": "Invalid pairing code"}))
    );
    let code = server.code(&admin);
    let wrong = if code == "000000" { "000001" } else { "000000" };
    assert_eq!(server.pair(wrong).0, 401);
    server.now.set(T0 + CODE_TTL_MS + 1);
    assert_eq!(
        server.pair(&code),
        (401, json!({"error": "Invalid pairing code"}))
    );
    // Still valid on its last millisecond.
    server.now.set(T0 + 10 * CODE_TTL_MS);
    let admin = server.admin();
    let again = server.code(&admin);
    server.now.set(T0 + 10 * CODE_TTL_MS + CODE_TTL_MS);
    assert_eq!(server.pair(&again).0, 201);
}

#[test]
fn the_pairing_body_is_checked() {
    let server = Server::new();
    let admin = server.admin();
    let code = server.code(&admin);
    let post = |body: Value| server.json("POST", PAIR, None, body);
    assert_eq!(post(json!({"name": "S"})).0, 400);
    assert_eq!(post(json!({"code": code})).0, 400);
    assert_eq!(post(json!({"code": code, "name": "S", "x": 1})).0, 400);
    assert_eq!(post(json!({"code": code, "name": "x".repeat(65)})).0, 400);
    assert_eq!(
        post(json!({"code": code, "name": "S", "url": "a\nb"})).0,
        400
    );
    assert_eq!(
        server.call("POST", PAIR, None, Some("text/plain"), "{}").0,
        415
    );
    assert_eq!(server.call("GET", PAIR, None, None, "").0, 405);
    // None of it spent the code.
    assert_eq!(post(json!({"code": code, "name": "S"})).0, 201);
}

#[test]
fn the_code_attempts_are_limited_apart_from_the_login() {
    let server = Server::new();
    let admin = server.admin();
    server.code(&admin);
    for _ in 0..MAX_ATTEMPTS {
        assert_eq!(server.pair("999999").0, 401);
    }
    assert_eq!(
        server.pair("999999"),
        (
            429,
            json!({"error": "Rate limit exceeded, retry in 1 minute"})
        )
    );
    // The login is not locked out by it.
    assert_eq!(server.admin().len(), 32);
    // A minute later the box answers again.
    server.now.set(T0 + 60_000);
    assert_eq!(server.pair("999999").0, 401);
}

#[test]
fn no_account_is_403_and_an_attached_box_refuses_a_second_code_or_pairing() {
    let bare = Server::with_home(Home::new(T0));
    assert_eq!(
        bare.json("POST", PAIR, None, json!({"code": "123456", "name": "S"}))
            .0,
        403
    );
    let (server, admin, _) = Server::attached();
    assert_eq!(
        server.json("POST", CODE, Some(&admin), json!({})),
        (409, json!({"error": "Already attached to Sowel"}))
    );
    assert_eq!(server.pair("123456").0, 409);
}

#[test]
fn the_status_says_who_the_box_is_attached_to_and_detach_revokes_the_token() {
    let server = Server::new();
    let admin = server.admin();
    assert_eq!(
        server.get(LINK, Some(&admin)),
        (
            200,
            json!({"attached": false, "name": null, "url": null, "attachedAt": null,
                   "boxAddress": null, "boxName": null, "connected": false})
        )
    );
    assert_eq!(server.call("DELETE", LINK, Some(&admin), None, "").0, 404);
    let (server, admin, token) = Server::attached();
    let (status, body) = server.get(LINK, Some(&admin));
    assert_eq!(status, 200);
    assert_eq!(body["attached"], true);
    assert_eq!(body["name"], "Sowel");
    assert_eq!(body["url"], "http://sowel.local:3000");
    assert!(body["attachedAt"].as_str().unwrap().ends_with('Z'));
    assert_eq!(server.get(LINK, None).0, 401);
    // Sowel's token may also detach; here the admin does.
    assert_eq!(
        server.call("DELETE", LINK, Some(&admin), None, ""),
        (204, Value::Null)
    );
    assert_eq!(server.get("/api/v1/zones", Some(&token)).0, 401);
    assert_eq!(server.get(LINK, Some(&admin)).1["attached"], false);
    // The box can be attached again.
    let code = server.code(&admin);
    assert_eq!(server.pair(&code).0, 201);
}

#[test]
fn the_link_is_written_hashed_in_its_own_file_and_loaded_back() {
    let storage = MemStorage::default();
    let server = Server::with_home(load_home(&&storage, T0).unwrap());
    lock(&server.home).load_auth(Some(account()));
    lock(&server.home).mark_auth_changed();
    let mut saver = Saver::new(&storage, T0).with_definition_delay(DEFINITION_DELAY_MS);
    saver.tick(&server.home, T0, false).unwrap();
    storage.files.borrow_mut().clear();
    let admin = server.admin();
    let code = server.code(&admin);
    let (_, body) = server.pair(&code);
    let token = body["token"].as_str().unwrap().to_string();
    for step in [1, 3] {
        saver
            .tick(&server.home, T0 + step * DEFINITION_DELAY_MS, false)
            .unwrap();
    }
    let text = storage.files.borrow().get(SOWEL_FILE).cloned().unwrap();
    assert!(text.contains("tokenHash"), "{text}");
    assert!(!text.contains(&token), "the token itself is never written");
    assert!(!text.contains(&token[4..]));
    // Nothing of it in `auth.json`, which an older build reads.
    let auth = storage
        .files
        .borrow()
        .get(AUTH_FILE)
        .cloned()
        .unwrap_or_default();
    assert!(
        !auth.contains("sowel") && !auth.contains("tokenHash"),
        "{auth}"
    );
    // A restart keeps the link; Sowel's token still opens the API.
    let restarted = Server::with_home(load_home(&&storage, T0).unwrap());
    assert_eq!(restarted.get("/api/v1/zones", Some(&token)).0, 200);
    assert_eq!(lock(&restarted.home).sowel_link().unwrap().name, "Sowel");
    // Detach writes the file without the link.
    let admin = server.admin();
    assert_eq!(server.call("DELETE", LINK, Some(&admin), None, "").0, 204);
    for step in [5, 8] {
        saver
            .tick(&server.home, T0 + step * DEFINITION_DELAY_MS, false)
            .unwrap();
    }
    let text = storage.files.borrow().get(SOWEL_FILE).cloned().unwrap();
    assert_eq!(text, r#"{"version":1}"#);
    let after = Server::with_home(load_home(&&storage, T0).unwrap());
    assert_eq!(after.get("/api/v1/zones", Some(&token)).0, 401);
}

#[test]
fn an_auth_json_from_before_the_link_loads_and_the_box_is_not_attached() {
    let storage = MemStorage::with(&[(AUTH_FILE, &to_file_json(Some(&account())))]);
    let home = load_home(&&storage, T0).unwrap();
    assert_eq!(home.account().unwrap().username, "admin");
    assert!(home.sowel_link().is_none());
    // The file `auth.json` of an attached box is the very same text.
    let (server, _, _) = Server::attached();
    assert_eq!(
        lock(&server.home).auth_json(),
        to_file_json(Some(&account()))
    );
}

#[test]
fn a_missing_or_corrupt_sowel_json_means_not_attached_never_a_failed_start() {
    let auth = to_file_json(Some(&account()));
    let good = link_file_json(Some(&SowelLink {
        token_hash: [9; 32],
        name: "Sowel".into(),
        url: None,
        attached_at: T0,
        account_id: account().id,
    }));
    let attached = load_home(
        &&MemStorage::with(&[(AUTH_FILE, &auth), (SOWEL_FILE, &good)]),
        T0,
    )
    .unwrap();
    assert_eq!(attached.sowel_link().unwrap().name, "Sowel");
    let bad_hash = good.replace(&"09".repeat(32), "abcd");
    let no_name = good.replace("Sowel", "");
    for text in [
        "not json",
        "",
        r#"{"version":2}"#,
        r#"{"version":1,"url":"x"}"#,
        r#"{"version":1,"extra":1}"#,
        bad_hash.as_str(),
        no_name.as_str(),
    ] {
        let storage = MemStorage::with(&[(AUTH_FILE, &auth), (SOWEL_FILE, text)]);
        let home = load_home(&&storage, T0).expect("the start never fails for it");
        assert!(home.sowel_link().is_none(), "{text}");
        assert!(home.account().is_some());
    }
    // A link with no account is not kept.
    let home = load_home(&&MemStorage::with(&[(SOWEL_FILE, &good)]), T0).unwrap();
    assert!(home.sowel_link().is_none());
}

#[test]
fn the_link_file_round_trips() {
    let link = SowelLink {
        token_hash: [9; 32],
        name: "Sowel".into(),
        url: Some("http://s".into()),
        attached_at: T0,
        account_id: account().id,
    };
    assert_eq!(
        parse_link_file(&link_file_json(Some(&link))),
        Ok(Some(link))
    );
    assert_eq!(link_file_json(None), r#"{"version":1}"#);
    assert_eq!(parse_link_file(r#"{"version":1}"#), Ok(None));
}

#[test]
fn a_factory_reset_detaches() {
    let (server, admin, token) = Server::attached();
    let (status, _) = server.json(
        "POST",
        "/api/v1/system/factory-reset",
        Some(&admin),
        json!({}),
    );
    assert_eq!(status, 204);
    assert!(lock(&server.home).sowel_link().is_none());
    assert_eq!(lock(&server.home).sowel_json(), r#"{"version":1}"#);
    assert!(lock(&server.home).sowel_changed());
    assert_eq!(server.get("/api/v1/zones", Some(&token)).0, 403);
}

#[test]
fn a_link_made_under_another_account_is_dropped_and_the_file_cleared() {
    // The scenario: attached, rolled back to a build that does not know the link, a factory reset
    // there (sowel.json untouched), a new setup (a new account id), then this build again.
    let link = |account_id| {
        link_file_json(Some(&SowelLink {
            token_hash: solite_core::auth::hash_token("swl_x"),
            name: "Sowel".into(),
            url: None,
            attached_at: T0,
            account_id,
        }))
    };
    let other = Id::parse("22222222-2222-4222-8222-222222222222").unwrap();
    let storage = MemStorage::with(&[
        (AUTH_FILE, &to_file_json(Some(&account()))),
        (SOWEL_FILE, &link(other)),
    ]);
    let server = Server::with_home(load_home(&&storage, T0).unwrap());
    assert!(lock(&server.home).sowel_link().is_none());
    assert_eq!(server.get("/api/v1/zones", Some("swl_x")).0, 401);
    // The file is written empty at the next save.
    let mut saver = Saver::new(&storage, T0).with_definition_delay(DEFINITION_DELAY_MS);
    for step in [0, 1, 3] {
        saver
            .tick(&server.home, T0 + step * DEFINITION_DELAY_MS, false)
            .unwrap();
    }
    assert_eq!(
        storage.files.borrow().get(SOWEL_FILE).map(String::as_str),
        Some(r#"{"version":1}"#)
    );
    // A link of this account is kept.
    let kept = MemStorage::with(&[
        (AUTH_FILE, &to_file_json(Some(&account()))),
        (SOWEL_FILE, &link(account().id)),
    ]);
    assert!(load_home(&&kept, T0).unwrap().sowel_link().is_some());
    // A file with no account id at all is not a link.
    assert!(parse_link_file(&link(account().id).replace("accountId", "other")).is_err());
}

#[test]
fn attach_and_detach_are_live_events_on_the_system_topic() {
    let server = Server::new();
    let admin = server.admin();
    let hub = lock(&server.home).live();
    let id = hub.connect().unwrap();
    assert!(hub.subscribe(id, r#"{"type":"subscribe","topics":["system"]}"#));
    let code = server.code(&admin);
    let (_, body) = server.pair(&code);
    let token = body["token"].as_str().unwrap().to_string();
    let batch: Vec<Value> = serde_json::from_str(&hub.take_batch(id).unwrap()).unwrap();
    assert_eq!(
        batch,
        vec![json!({"type": "system.sowel.changed", "attached": true})]
    );
    server.call("DELETE", LINK, Some(&token), None, "");
    let batch: Vec<Value> = serde_json::from_str(&hub.take_batch(id).unwrap()).unwrap();
    assert_eq!(
        batch,
        vec![json!({"type": "system.sowel.changed", "attached": false})]
    );
}

#[test]
fn a_detach_asks_the_clients_of_sowels_token_to_close_and_no_other() {
    let (server, admin, token) = Server::attached();
    let hub = lock(&server.home).live();
    let (sowel_client, page) = (hub.connect_sowel().unwrap(), hub.connect().unwrap());
    assert!(lock(&server.home).is_sowel_token(&token));
    assert!(!lock(&server.home).is_sowel_token(&admin));
    assert_eq!(hub.close_request(sowel_client), None);
    assert_eq!(server.call("DELETE", LINK, Some(&admin), None, "").0, 204);
    assert_eq!(hub.close_request(sowel_client), Some(4001));
    assert_eq!(hub.close_request(page), None);
    // A factory reset of an attached box does the same.
    let (server, admin, _) = Server::attached();
    let hub = lock(&server.home).live();
    let client = hub.connect_sowel().unwrap();
    server.json(
        "POST",
        "/api/v1/system/factory-reset",
        Some(&admin),
        json!({}),
    );
    assert_eq!(hub.close_request(client), Some(4001));
}

// ---- Sowel's token is a standard session plus its own detach (spec 100, D125) ----

/// An attached box with a zone, a light and a mode, and the tokens of the administrator and Sowel.
struct Linked {
    server: Server,
    admin: String,
    token: String,
    zone: String,
    light: String,
    mode: String,
}

fn linked() -> Linked {
    let mut rig = Rig::new();
    let zone = rig.zone("Garage");
    let relay = rig.relay(0x7A);
    let light = rig.equipment("Light", "light_onoff", &zone, &[&relay]);
    let (status, mode) = rig.post("/api/v1/modes", json!({"name": "Away"}));
    assert_eq!(status, 201, "{mode}");
    let mode = mode["id"].as_str().unwrap().to_string();
    let server = Server::with_home(rig.home);
    lock(&server.home).load_auth(Some(account()));
    let admin = server.admin();
    let code = server.code(&admin);
    let (status, body) = server.pair(&code);
    assert_eq!(status, 201, "{body}");
    let token = body["token"].as_str().unwrap().to_string();
    Linked {
        server,
        admin,
        token,
        zone,
        light,
        mode,
    }
}

fn refused(server: &Server, method: &str, path: &str, token: &str, body: &str) -> (u16, Value) {
    server.call(method, path, Some(token), Some("application/json"), body)
}

const LISTS: [&str; 7] = [
    "/api/v1/devices",
    "/api/v1/zones",
    "/api/v1/equipments",
    "/api/v1/recipes",
    "/api/v1/recipe-instances",
    "/api/v1/modes",
    "/api/v1/health",
];

#[test]
fn sowels_token_reads_the_lists_the_link_and_the_health() {
    let l = linked();
    for path in LISTS.into_iter().chain([LINK]) {
        assert_eq!(l.server.get(path, Some(&l.token)).0, 200, "{path}");
    }
}

#[test]
fn sowels_token_orders_an_equipment_and_a_zone() {
    let l = linked();
    // The order is queued for the radio: the reply is the 202 of an order in flight.
    let path = format!("/api/v1/equipments/{}/orders/state", l.light);
    let (status, body) = l
        .server
        .json("POST", &path, Some(&l.token), json!({"value": true}));
    assert_eq!(status, 202, "{body}");
    let (status, body) = l.server.json(
        "POST",
        &format!("/api/v1/zones/{}/orders/state", l.zone),
        Some(&l.token),
        json!({"value": true}),
    );
    assert_ne!(status, 403, "{body}");
}

#[test]
fn sowels_token_switches_a_mode_and_runs_a_recipe_action() {
    let l = linked();
    for action in ["activate", "deactivate"] {
        let path = format!("/api/v1/modes/{}/{action}", l.mode);
        assert_eq!(
            l.server.json("POST", &path, Some(&l.token), json!({})).0,
            200
        );
    }
    let path = format!("/api/v1/modes/{GHOST}/activate");
    assert_eq!(
        l.server.json("POST", &path, Some(&l.token), json!({})).0,
        404
    );
    let path = format!("/api/v1/recipe-instances/{GHOST}/actions");
    // The action reaches the recipes (an instance that does not run is the box's 400), not the gate.
    let (status, body) = l
        .server
        .json("POST", &path, Some(&l.token), json!({"action": "go"}));
    assert_eq!(
        (status, body["error"].as_str()),
        (400, Some("Instance not running"))
    );
}

#[test]
fn sowels_token_detaches_the_box_and_is_refused_at_once() {
    let l = linked();
    let hub = lock(&l.server.home).live();
    let client = hub.connect_sowel().unwrap();
    assert_eq!(
        l.server.call("DELETE", LINK, Some(&l.token), None, ""),
        (204, Value::Null)
    );
    assert_eq!(l.server.get("/api/v1/zones", Some(&l.token)).0, 401);
    assert_eq!(l.server.get(LINK, Some(&l.admin)).1["attached"], false);
    assert_eq!(
        hub.close_request(client),
        Some(4001),
        "the live link closes"
    );
}

fn refused_writes(l: &Linked) -> Vec<(&'static str, String)> {
    let z = &l.zone;
    vec![
        ("POST", "/api/v1/zones".into()),
        ("PUT", format!("/api/v1/zones/{z}")),
        ("DELETE", format!("/api/v1/zones/{z}")),
        ("POST", "/api/v1/equipments".into()),
        ("POST", format!("/api/v1/equipments/{}/bindings", l.light)),
        ("POST", "/api/v1/recipe-instances".into()),
        ("PUT", "/api/v1/settings".into()),
        ("POST", "/api/v1/backup".into()),
        ("POST", "/api/v1/system/factory-reset".into()),
        ("POST", "/api/v1/integrations/solite/permit-join".into()),
        ("POST", "/api/v1/system/sowel/pairing-code".into()),
        ("DELETE", "/api/v1/system/sowel/".into()),
        ("DELETE", "/api/v1/system/resources".into()),
        ("DELETE", "/api/v1/system/sowel/extra".into()),
    ]
}

/// The admin writes that act on the box itself (update, restart, recipes, users): refused for the
/// token only here, since an administrator's call would really run them.
fn refused_box_writes() -> Vec<(&'static str, String)> {
    let id = GHOST;
    vec![
        ("POST", "/api/v1/system/update".into()),
        ("POST", "/api/v1/system/version/check".into()),
        ("POST", "/api/v1/system/restart".into()),
        ("POST", "/api/v1/plugins/install".into()),
        ("POST", format!("/api/v1/plugins/{id}/uninstall")),
        ("POST", "/api/v1/plugins/store/refresh".into()),
        ("POST", "/api/v1/users".into()),
        ("PUT", format!("/api/v1/users/{id}")),
        ("POST", "/api/v1/dashboard/widgets".into()),
        ("POST", "/api/v1/modes".into()),
    ]
}

#[test]
fn sowels_token_is_403_on_every_other_write_before_the_body_is_read() {
    let l = linked();
    let mut writes = refused_writes(&l);
    writes.extend(refused_box_writes());
    for (method, path) in writes {
        let (status, body) = refused(&l.server, method, &path, &l.token, "{}");
        assert_eq!(
            (status, body["error"].as_str()),
            (403, Some(ADMIN_ONLY)),
            "{method} {path}"
        );
        // The gate answers first: a body that would be a 400, 413 or 415 is a 403.
        for (ct, text) in [
            (Some("application/json"), "not json {".to_string()),
            (Some("application/json"), "x".repeat(2_000_000)),
            (Some("text/plain"), "{}".to_string()),
            (Some("application/octet-stream"), "x".repeat(4096)),
            (None, "{}".to_string()),
        ] {
            let (status, body) = l.server.call(method, &path, Some(&l.token), ct, &text);
            assert_eq!(
                (status, body["error"].as_str()),
                (403, Some(ADMIN_ONLY)),
                "{method} {path}"
            );
        }
    }
    // The link is kept by all of it.
    assert_eq!(l.server.get(LINK, Some(&l.admin)).1["attached"], true);
}

#[test]
fn sowels_token_is_403_on_the_reads_a_standard_session_is_refused() {
    let l = linked();
    for path in [
        "/api/v1/users",
        "/api/v1/backup",
        "/api/v1/settings",
        "/api/v1/system/resources",
        "/api/v1/system/supervisor",
        "/api/v1/system/health",
        "/api/v1/integrations/solite/permit-join",
    ] {
        let (status, body) = l.server.get(path, Some(&l.token));
        assert_eq!(
            (status, body["error"].as_str()),
            (403, Some(ADMIN_ONLY)),
            "{path}"
        );
    }
}

#[test]
fn sowels_token_has_no_account_behind_it() {
    let l = linked();
    let (status, body) = l.server.get("/api/v1/me", Some(&l.token));
    assert_eq!(
        (status, body["error"].as_str()),
        (401, Some("Not authenticated"))
    );
    let (status, body) = l.server.json(
        "PUT",
        "/api/v1/me",
        Some(&l.token),
        json!({"displayName": "x"}),
    );
    assert_eq!(
        (status, body["error"].as_str()),
        (401, Some("Not authenticated"))
    );
}

fn safe_mode(server: &Server) {
    lock(&server.home).set_supervision(Status {
        mode: Mode::Safe,
        boot_cause: "panic",
        last_incident: Some("panic"),
        restarts_last_hour: 3,
        restarts_last_day: 3,
    });
}

#[test]
fn in_safe_mode_the_token_reads_orders_are_503_refusals_stay_403_and_the_detach_passes() {
    let l = linked();
    safe_mode(&l.server);
    assert_eq!(l.server.get("/api/v1/zones", Some(&l.token)).0, 200);
    let path = format!("/api/v1/equipments/{}/orders/state", l.light);
    assert_eq!(
        l.server
            .json("POST", &path, Some(&l.token), json!({"value": true}))
            .0,
        503
    );
    assert_eq!(
        l.server
            .json(
                "POST",
                "/api/v1/zones",
                Some(&l.token),
                json!({"name": "x"})
            )
            .0,
        403
    );
    // The link is breakable from Sowel's side in safe mode too (spec 110 review, D129): a Sowel
    // whose box is stuck must not be stuck with it.
    assert_eq!(
        l.server.call("DELETE", LINK, Some(&l.token), None, ""),
        (204, Value::Null)
    );
    assert_eq!(l.server.get("/api/v1/zones", Some(&l.token)).0, 401);
    assert_eq!(l.server.get(LINK, Some(&l.admin)).1["attached"], false);
}

#[test]
fn in_safe_mode_the_administrator_detaches_and_attaches_again() {
    let (server, admin, token) = Server::attached();
    safe_mode(&server);
    assert_eq!(server.call("DELETE", LINK, Some(&admin), None, "").0, 204);
    assert_eq!(server.get("/api/v1/zones", Some(&token)).0, 401);
    // The pairing code and the pairing are not the engine's: they pass in safe mode.
    let code = server.code(&admin);
    let (status, body) = server.pair(&code);
    assert_eq!(status, 201, "{body}");
    let token = body["token"].as_str().unwrap();
    assert_eq!(server.get("/api/v1/zones", Some(token)).0, 200);
    assert_eq!(server.get(LINK, Some(&admin)).1["attached"], true);
    // The other writes of the safe mode stay refused.
    assert_eq!(
        server
            .json("POST", "/api/v1/zones", Some(&admin), json!({"name": "x"}))
            .0,
        503
    );
}

#[test]
fn in_safe_mode_the_detach_and_the_pairing_are_written_without_the_saver() {
    // The box's safe mode runs no saver (spec 036): the link's file is written on its own, by the
    // server, right after the request that changed it.
    let storage = MemStorage::default();
    let (server, admin, _token) = Server::attached();
    assert_eq!(
        save_sowel_link(&&storage, &server.home),
        Ok(true),
        "the pairing is written"
    );
    let text = storage.files.borrow().get(SOWEL_FILE).cloned().unwrap();
    assert!(text.contains("tokenHash"), "{text}");
    assert_eq!(
        save_sowel_link(&&storage, &server.home),
        Ok(false),
        "nothing changed: nothing written"
    );
    safe_mode(&server);
    assert_eq!(server.call("DELETE", LINK, Some(&admin), None, "").0, 204);
    assert_eq!(save_sowel_link(&&storage, &server.home), Ok(true));
    let text = storage.files.borrow().get(SOWEL_FILE).cloned().unwrap();
    assert_eq!(text, r#"{"version":1}"#);
    // A restart reads the box detached.
    let after = Server::with_home(load_home(&&storage, T0).unwrap());
    assert_eq!(lock(&after.home).sowel_link(), None);
}

/// The server's files, as the host and the box give the home: the link is written through them.
fn with_files(server: &Server) -> SyncStorage {
    let files = SyncStorage::default();
    lock(&server.home).set_impact_storage(Arc::new(files.clone()));
    files
}

#[test]
fn the_pairing_and_the_detach_are_written_before_they_answer_in_every_mode() {
    // A box switched off as Sowel reads the answer keeps what Sowel was told (D129): the file is
    // read straight after the answer, before any saver's tick.
    for safe in [false, true] {
        let server = Server::new();
        let files = with_files(&server);
        if safe {
            safe_mode(&server);
        }
        let admin = server.admin();
        let code = server.code(&admin);
        assert_eq!(files.text(SOWEL_FILE), None, "a code is not the link");
        let (status, body) = server.pair(&code);
        assert_eq!(status, 201, "{body}");
        let text = files.text(SOWEL_FILE).expect("the pairing is written");
        assert!(text.contains("tokenHash"), "{text}");
        // Nothing left for the saver: its own write, would it come, is the same content.
        assert!(!lock(&server.home).sowel_changed(), "safe: {safe}");
        assert_eq!(server.call("DELETE", LINK, Some(&admin), None, "").0, 204);
        assert_eq!(files.text(SOWEL_FILE).as_deref(), Some(r#"{"version":1}"#));
        assert!(!lock(&server.home).sowel_changed(), "safe: {safe}");
        // A restart reads the box detached.
        let after = Server::with_home(load_home(&files, T0).unwrap());
        assert_eq!(lock(&after.home).sowel_link(), None);
    }
}

#[test]
fn sowels_own_detach_is_written_before_it_answers() {
    let (server, _admin, token) = Server::attached();
    let files = with_files(&server);
    assert_eq!(server.call("DELETE", LINK, Some(&token), None, "").0, 204);
    assert_eq!(files.text(SOWEL_FILE).as_deref(), Some(r#"{"version":1}"#));
}

#[test]
fn a_request_on_the_link_answers_after_the_savers_write_of_it_ends() {
    // The saver took the change first and is writing the file: the request waits for that write
    // rather than answer while it is in flight (one writer of the file at a time, D129).
    let server = Server::new();
    let files = with_files(&server);
    let admin = server.admin();
    lock(&server.home).mark_sowel_changed();
    files.set_delay(std::time::Duration::from_millis(300));
    let (tx, rx) = std::sync::mpsc::channel();
    files.notify(tx);
    let home = Arc::clone(&server.home);
    let saver_files = files.clone();
    let saver = std::thread::spawn(move || {
        Saver::new(saver_files, T0)
            .tick(&home, T0 + DEFINITION_DELAY_MS, true)
            .unwrap();
    });
    while rx.recv().unwrap() != SOWEL_FILE {}
    // Not attached: the detach changes nothing, and still answers only once the file is written.
    assert_eq!(server.call("DELETE", LINK, Some(&admin), None, "").0, 404);
    // The saver's write sleeps 300 ms before it stores the file: answered earlier, there would be
    // none yet.
    assert_eq!(files.text(SOWEL_FILE).as_deref(), Some(r#"{"version":1}"#));
    saver.join().unwrap();
}

#[test]
fn during_an_export_the_link_is_left_to_the_saver() {
    let server = Server::new();
    let files = with_files(&server);
    let admin = server.admin();
    let code = server.code(&admin);
    let ticket = lock(&server.home).backup_begin(false).unwrap();
    assert!(ticket.hold_for_export());
    let (status, body) = server.pair(&code);
    assert_eq!(status, 201, "{body}");
    // The export reads the files: nothing is written under it, the change stays marked.
    assert_eq!(files.text(SOWEL_FILE), None);
    assert!(lock(&server.home).sowel_changed());
    drop(ticket);
    assert_eq!(save_sowel_link(&files, &server.home), Ok(true));
    assert!(files.text(SOWEL_FILE).unwrap().contains("tokenHash"));
}

#[test]
fn a_write_that_ends_keeps_the_mark_of_another_still_running() {
    // The saver and a request may write at once (D129): the first to end must not let an export
    // start under the other's write.
    let server = Server::new();
    let state = lock(&server.home).backup_state();
    let first = state.try_write().unwrap();
    let second = state.try_write().unwrap();
    drop(first);
    let ticket = lock(&server.home).backup_begin(false).unwrap();
    assert!(!ticket.hold_for_export(), "a write is still running");
    drop(second);
    assert!(ticket.hold_for_export());
}

#[test]
fn the_administrator_is_unchanged_while_attached() {
    let l = linked();
    let (status, body) = l.server.json(
        "POST",
        "/api/v1/zones",
        Some(&l.admin),
        json!({"name": "Hall"}),
    );
    assert_eq!(status, 201, "{body}");
    for (method, path) in refused_writes(&l) {
        let (_, body) = refused(&l.server, method, &path, &l.admin, "{}");
        assert_ne!(body["error"].as_str(), Some(ADMIN_ONLY), "{method} {path}");
    }
}

#[test]
fn a_link_made_before_110a_reads_and_orders_but_cannot_delete() {
    // `sowel.json` in the shape of spec 064, written as an older build wrote it.
    let token = "swl_before-110a";
    let hash = solite_core::auth::hash_token(token);
    let link = SowelLink {
        token_hash: hash,
        name: "Sowel".into(),
        url: None,
        attached_at: T0,
        account_id: account().id,
    };
    let loaded = parse_link_file(&link_file_json(Some(&link))).unwrap();
    let mut rig = Rig::new();
    let zone = rig.zone("Garage");
    let relay = rig.relay(0x7A);
    let light = rig.equipment("Light", "light_onoff", &zone, &[&relay]);
    let server = Server::with_home(rig.home);
    lock(&server.home).load_auth(Some(account()));
    lock(&server.home).load_sowel_link(loaded);
    assert_eq!(server.get("/api/v1/zones", Some(token)).0, 200);
    let path = format!("/api/v1/equipments/{light}/orders/state");
    assert_eq!(
        server
            .json("POST", &path, Some(token), json!({"value": true}))
            .0,
        202
    );
    assert_eq!(
        server
            .call(
                "DELETE",
                &format!("/api/v1/zones/{zone}"),
                Some(token),
                None,
                ""
            )
            .0,
        403
    );
}

#[test]
fn a_detached_box_refuses_the_old_token_everywhere() {
    let l = linked();
    assert_eq!(
        l.server.call("DELETE", LINK, Some(&l.admin), None, "").0,
        204
    );
    for path in LISTS
        .into_iter()
        .filter(|p| !p.ends_with("/health"))
        .chain([LINK])
    {
        assert_eq!(l.server.get(path, Some(&l.token)).0, 401, "{path}");
    }
}

#[test]
fn every_call_sowels_spec_230_makes_passes_the_gate() {
    let mut rig = Rig::new();
    let zone = rig.zone("Garage");
    let relay = rig.relay(0x7A);
    let light = rig.equipment("Light", "light_onoff", &zone, &[&relay]);
    let server = Server::with_home(rig.home);
    lock(&server.home).load_auth(Some(account()));
    let admin = server.admin();
    let code = server.code(&admin);
    // The pairing: public, 201.
    let (status, body) = server.pair(&code);
    assert_eq!(status, 201, "{body}");
    let token = body["token"].as_str().unwrap().to_string();
    for path in LISTS {
        assert_eq!(server.get(path, Some(&token)).0, 200, "{path}");
    }
    let path = format!("/api/v1/equipments/{light}/orders/state");
    assert_eq!(
        server
            .json("POST", &path, Some(&token), json!({"value": true}))
            .0,
        202
    );
    assert_eq!(server.call("DELETE", LINK, Some(&token), None, "").0, 204);
}

// ---- The card's state: the box's address and name, and whether Sowel is connected (spec 103) ----

const LAN_NAME: &str = "solite-a1b2c3";
const LAN_IP: std::net::Ipv4Addr = std::net::Ipv4Addr::new(192, 168, 1, 20);

fn link_from_lan(
    server: &Server,
    admin: &str,
    address: Option<std::net::Ipv4Addr>,
    port: u16,
) -> Value {
    let reach = Reach::Lan {
        name: LAN_NAME,
        address,
    };
    let (status, body) = server.call_from(
        reach,
        port,
        "192.168.1.20",
        "GET",
        LINK,
        Some(admin),
        None,
        "",
    );
    assert_eq!(status, 200, "{body}");
    body
}

#[test]
fn a_lan_request_gets_the_boxs_address_and_name_and_the_old_fields_as_before() {
    let server = Server::new();
    let admin = server.admin();
    let body = link_from_lan(&server, &admin, Some(LAN_IP), 80);
    assert_eq!(
        body,
        json!({"attached": false, "name": null, "url": null, "attachedAt": null,
               "boxAddress": "http://192.168.1.20", "boxName": "solite-a1b2c3.local",
               "connected": false})
    );
}

#[test]
fn a_port_other_than_80_is_in_the_address() {
    let server = Server::new();
    let admin = server.admin();
    let body = link_from_lan(&server, &admin, Some(LAN_IP), 8080);
    assert_eq!(body["boxAddress"], "http://192.168.1.20:8080");
}

#[test]
fn an_unreadable_address_is_null_and_the_name_stays() {
    let server = Server::new();
    let admin = server.admin();
    let body = link_from_lan(&server, &admin, None, 80);
    assert_eq!(body["boxAddress"], Value::Null);
    assert_eq!(body["boxName"], "solite-a1b2c3.local");
}

#[test]
fn a_loopback_request_has_no_address_and_no_name() {
    let server = Server::new();
    let admin = server.admin();
    let (_, body) = server.get(LINK, Some(&admin));
    assert_eq!(body["boxAddress"], Value::Null);
    assert_eq!(body["boxName"], Value::Null);
}

#[test]
fn connected_follows_the_sowel_client_of_the_hub_while_attached() {
    let (server, admin, _token) = Server::attached();
    let connected = |server: &Server| server.get(LINK, Some(&admin)).1["connected"].clone();
    let hub = lock(&server.home).live();
    // No Sowel client, or only page clients.
    assert_eq!(connected(&server), false);
    let page = hub.connect().unwrap();
    assert_eq!(connected(&server), false);
    // A Sowel client seated.
    let sowel = hub.connect_sowel().unwrap();
    assert_eq!(connected(&server), true);
    // Disconnected.
    hub.disconnect(sowel);
    assert_eq!(connected(&server), false);
    hub.disconnect(page);
}

#[test]
fn detached_a_sowel_client_still_in_the_hub_is_not_connected() {
    let (server, admin, _token) = Server::attached();
    let hub = lock(&server.home).live();
    let _sowel = hub.connect_sowel().unwrap();
    assert_eq!(server.call("DELETE", LINK, Some(&admin), None, "").0, 204);
    assert!(hub.sowel_connected(), "the client is still in the hub");
    assert_eq!(server.get(LINK, Some(&admin)).1["connected"], false);
}

// ---- The bare safe mode: a home that is not loaded is not a token revoked ----

fn supervised(server: &Server, mode: Mode) {
    lock(&server.home).set_supervision(Status {
        mode,
        boot_cause: "panic",
        last_incident: Some("panic"),
        restarts_last_hour: 3,
        restarts_last_day: 3,
    });
}

#[test]
fn a_home_that_is_not_loaded_closes_with_try_again_and_answers_503() {
    let (_, _, token) = Server::attached();
    // What `safe_home` serves in the bare safe mode, or when the files cannot be read (`Safe`).
    for mode in [Mode::SafeBare, Mode::Safe] {
        let server = Server::with_home(Home::new(T0));
        supervised(&server, mode);
        assert_eq!(
            handshake_refusal(&lock(&server.home), Some(&token), T0),
            Some((1013, "Home not loaded")),
            "{mode:?}"
        );
        for (method, path) in [
            ("GET", "/api/v1/devices"),
            ("GET", "/api/v1/equipments"),
            ("GET", LINK),
            ("DELETE", LINK),
            ("POST", "/api/v1/equipments/x/orders/state"),
        ] {
            let (status, body) = server.json(method, path, Some(&token), json!({}));
            assert_eq!(status, 503, "{mode:?} {method} {path}");
            assert_eq!(body["error"], "Safe mode: the home is not loaded");
        }
        // Never a version: Sowel does not take the box for connected, and tries again.
        let (status, body) = server.get("/api/v1/health", Some(&token));
        assert_eq!((status, body.get("version")), (200, None));
        // Without a token, as ever.
        assert_eq!(
            handshake_refusal(&lock(&server.home), None, T0),
            Some((4001, "Authentication required"))
        );
    }
}

#[test]
fn a_token_truly_revoked_stays_4001_and_401_in_every_mode() {
    for mode in [Mode::Normal, Mode::Safe, Mode::SafeBare] {
        let (server, admin, token) = Server::attached();
        supervised(&server, mode);
        assert_eq!(
            handshake_refusal(&lock(&server.home), Some(&token), T0),
            None
        );
        assert_eq!(server.call("DELETE", LINK, Some(&admin), None, "").0, 204);
        assert_eq!(
            handshake_refusal(&lock(&server.home), Some(&token), T0),
            Some((4001, "Invalid token")),
            "{mode:?}"
        );
        assert_eq!(server.get("/api/v1/zones", Some(&token)).0, 401, "{mode:?}");
    }
    // A blank box, or one reset, in normal mode: nothing to come back to.
    let blank = Server::with_home(Home::new(T0));
    assert_eq!(
        handshake_refusal(&lock(&blank.home), Some("swl_00"), T0),
        Some((4001, "Invalid token"))
    );
    assert_eq!(blank.get("/api/v1/zones", Some("swl_00")).0, 403);
}
