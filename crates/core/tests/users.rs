//! The local users (spec 077): up to 8 accounts, the first in `auth.json` and the others in
//! `users.json` (read on demand, never held), two roles, sessions that carry their account, Sowel's
//! role gate, `/users` and `/me`, the factory reset. Called through `handle_guarded`, as the host
//! does, so the gate and the three-phase hashes are the real ones.

mod support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Value, json};
use solite_core::api::{Reach, Reply, Request, handle_guarded};
use solite_core::auth::{
    Account, AlwaysConfirmed, Language, LocalUser, MAX_ACCOUNTS, MAX_SESSIONS,
    MAX_USERS_FILE_BYTES, PasswordHash, Role, SowelLink, TOKEN_PREFIX, hash_token,
    hashes_on_this_thread, parse_users_file, set_hash_hook, users_parts,
};
use solite_core::devices::{Id, lock};
use solite_core::engine::{USERS_FILE, load_home};
use solite_core::home::Home;
use solite_core::supervisor::{Mode, Status};
use support::{HOST, PORT, Random, SharedFiles, T0, counter};

const PASSWORD: &str = "correct horse battery";
const OWNER: &str = "11111111-1111-4111-8111-111111111111";
const GHOST: &str = "99999999-9999-4999-8999-999999999999";
const ADMIN_ONLY: &str = "Admin access required";

fn first_id() -> Id {
    Id::parse(OWNER).unwrap()
}

/// One hash of `PASSWORD`, made once: the tests that need many accounts share it.
fn hash() -> PasswordHash {
    static HASH: OnceLock<PasswordHash> = OnceLock::new();
    HASH.get_or_init(|| PasswordHash::new(PASSWORD, [7; 16]))
        .clone()
}

fn first_account() -> Account {
    Account {
        id: first_id(),
        username: "admin".into(),
        display_name: "Owner".into(),
        language: Language::En,
        created_at: T0,
        password: hash(),
    }
}

fn local(n: u8, name: &str, role: Role, enabled: bool) -> LocalUser {
    LocalUser {
        id: Id::from_random([n; 16]),
        username: name.into(),
        display_name: format!("Name of {name}"),
        role,
        language: Language::Fr,
        enabled,
        created_at: T0 + u64::from(n),
        password: hash(),
    }
}

/// The text of a `users.json` of the first account's, made of these accounts.
fn users_text(users: &[LocalUser]) -> String {
    users_parts(first_id(), users).concat()
}

struct Server {
    home: Arc<Mutex<Home>>,
    files: SharedFiles,
    now: Cell<u64>,
    random: RefCell<Random>,
}

impl Server {
    /// A home with the first account `admin`, its files in memory.
    fn new() -> Server {
        let files = SharedFiles::default();
        let mut home = Home::new(T0);
        home.set_presence(AlwaysConfirmed);
        home.load_auth(Some(first_account()));
        home.set_impact_storage(Arc::new(files.clone()));
        Server {
            home: Arc::new(Mutex::new(home)),
            files,
            now: Cell::new(T0),
            random: RefCell::new(counter()),
        }
    }

    /// The same, with these accounts already in `users.json`.
    fn with_users(users: &[LocalUser]) -> Server {
        let server = Server::new();
        server.files.put(USERS_FILE, &users_text(users));
        server
    }

    fn send(&self, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, Value) {
        let header = token.map(|t| format!("Bearer {t}"));
        let mut random =
            |buffer: &mut [u8]| -> Result<(), String> { (self.random.borrow_mut())(buffer) };
        let reply = handle_guarded(
            &self.home,
            &Request {
                method,
                path,
                host: Some(HOST),
                port: PORT,
                reach: Reach::Loopback,
                content_type: Some("application/json"),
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

    fn call(&self, method: &str, path: &str, token: &str, body: Value) -> (u16, Value) {
        self.send(method, path, Some(token), &body.to_string())
    }

    fn get(&self, path: &str, token: &str) -> (u16, Value) {
        self.send("GET", path, Some(token), "")
    }

    fn login(&self, username: &str, password: &str) -> (u16, Value) {
        self.send(
            "POST",
            "/api/v1/auth/login",
            None,
            &json!({"username": username, "password": password}).to_string(),
        )
    }

    /// The access token of a login that must work.
    fn token(&self, username: &str) -> String {
        let (status, body) = self.login(username, PASSWORD);
        assert_eq!(status, 200, "{username}: {body}");
        body["accessToken"].as_str().unwrap().to_string()
    }

    fn admin(&self) -> String {
        self.token("admin")
    }

    /// The accounts of `users.json`, as written.
    fn file(&self) -> UsersView {
        UsersView(
            parse_users_file(&self.files.text(USERS_FILE).expect("users.json")).expect("valid"),
        )
    }

    fn is_live(&self, token: &str) -> bool {
        self.get("/api/v1/zones", token).0 == 200
    }
}

struct UsersView(solite_core::auth::UsersFile);

impl UsersView {
    fn names(&self) -> Vec<&str> {
        self.0.users.iter().map(|u| u.username.as_str()).collect()
    }

    fn of(&self, name: &str) -> &LocalUser {
        self.0.users.iter().find(|u| u.username == name).unwrap()
    }
}

fn error(body: &Value) -> &str {
    body["error"].as_str().unwrap_or("")
}

fn create(server: &Server, token: &str, name: &str, role: Option<&str>) -> (u16, Value) {
    let mut body =
        json!({"username": name, "password": PASSWORD, "displayName": format!("N {name}")});
    if let Some(role) = role {
        body["role"] = json!(role);
    }
    server.call("POST", "/api/v1/users", token, body)
}

// ---- /users ----

#[test]
fn the_admin_creates_a_standard_user_and_an_admin_in_sowels_json() {
    let server = Server::new();
    let admin = server.admin();
    let (status, lea) = create(&server, &admin, "lea", None);
    assert_eq!(status, 201, "{lea}");
    let mut keys: Vec<&str> = lea
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "createdAt",
            "displayName",
            "enabled",
            "id",
            "lastLoginAt",
            "preferences",
            "role",
            "username"
        ]
    );
    assert_eq!(lea["role"], "standard");
    assert_eq!(lea["enabled"], true);
    assert_eq!(lea["lastLoginAt"], Value::Null);
    assert_eq!(lea["preferences"], json!({"language": "fr"}));
    assert_eq!(lea["displayName"], "N lea");
    assert!(lea["createdAt"].as_str().unwrap().ends_with('Z'));
    let (status, paul) = create(&server, &admin, "paul", Some("admin"));
    assert_eq!((status, paul["role"].as_str()), (201, Some("admin")));
    // The list: the first account first, then in the order they were made.
    let (status, list) = server.get("/api/v1/users", &admin);
    assert_eq!(status, 200);
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["username"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["admin", "lea", "paul"]);
    // The file holds both, and no last login.
    assert_eq!(server.file().names(), ["lea", "paul"]);
    assert!(
        !server
            .files
            .text(USERS_FILE)
            .unwrap()
            .contains("lastLoginAt")
    );
    assert_eq!(server.file().0.owner, first_id());
}

#[test]
fn a_duplicate_username_is_409_the_first_accounts_included() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let admin = server.admin();
    for name in ["lea", "admin"] {
        let (status, body) = create(&server, &admin, name, None);
        assert_eq!(
            (status, error(&body)),
            (409, "Username already exists"),
            "{name}"
        );
    }
    assert_eq!(server.file().names(), ["lea"]);
}

#[test]
fn the_eighth_other_account_is_409_too_many_users() {
    let users: Vec<LocalUser> = (1..=6)
        .map(|n| local(n, &format!("user{n}"), Role::Standard, true))
        .collect();
    let server = Server::with_users(&users);
    let admin = server.admin();
    // 1 first + 6 + 1 = 8 accounts: the last one fits.
    let (status, body) = create(&server, &admin, "seventh", None);
    assert_eq!(status, 201, "{body}");
    let before = server.files.text(USERS_FILE).unwrap();
    let (status, body) = create(&server, &admin, "ninth", None);
    assert_eq!((status, error(&body)), (409, "Too many users"));
    assert_eq!(server.files.text(USERS_FILE).unwrap(), before);
    assert_eq!(server.file().0.users.len() + 1, MAX_ACCOUNTS);
}

#[test]
fn a_create_whose_file_would_pass_4_kib_is_409_too_many_users() {
    let server = Server::new();
    let admin = server.admin();
    // Names of 64 characters of two bytes each: fewer than seven fit in 4 KiB.
    let mut made = 0;
    let refused = loop {
        let name = format!("{}{made}", "é".repeat(63));
        let body = json!({"username": name, "password": PASSWORD, "displayName": "é".repeat(64)});
        let (status, body) = server.call("POST", "/api/v1/users", &admin, body);
        if status != 201 {
            break (status, error(&body).to_string());
        }
        made += 1;
        assert!(made < MAX_ACCOUNTS, "the cap was never reached");
    };
    assert_eq!(refused, (409, "Too many users".to_string()));
    assert!((1..MAX_ACCOUNTS - 1).contains(&made), "{made} accounts fit");
    let text = server.files.text(USERS_FILE).unwrap();
    assert!(text.len() <= MAX_USERS_FILE_BYTES, "{} bytes", text.len());
    assert_eq!(server.file().0.users.len(), made);
}

#[test]
fn a_name_past_its_bound_a_control_character_and_a_short_password_are_400() {
    let server = Server::new();
    let admin = server.admin();
    let good = json!({"username": "lea", "password": PASSWORD, "displayName": "Lea"});
    let cases = [
        ("username", json!("x".repeat(65))),
        ("username", json!("")),
        ("username", json!("a\tb")),
        ("displayName", json!("Le\u{7}a")),
        ("displayName", json!("d".repeat(65))),
        ("displayName", json!("")),
        ("password", json!("1234567")),
        ("password", json!("p".repeat(129))),
        ("role", json!("root")),
        ("role", json!(3)),
    ];
    for (field, value) in cases {
        let mut body = good.clone();
        body[field] = value.clone();
        let (status, answer) = server.call("POST", "/api/v1/users", &admin, body);
        assert_eq!(
            (status, error(&answer)),
            (400, format!("Invalid field: {field}").as_str()),
            "{field}: {value}"
        );
    }
    let (status, answer) = server.call(
        "POST",
        "/api/v1/users",
        &admin,
        json!({"username": "lea", "password": PASSWORD}),
    );
    assert_eq!(
        (status, error(&answer)),
        (400, "Missing field: displayName")
    );
    assert!(server.files.text(USERS_FILE).is_none(), "nothing written");
    // A unknown field is ignored, as Sowel's.
    let mut body = good;
    body["other"] = json!(1);
    assert_eq!(server.call("POST", "/api/v1/users", &admin, body).0, 201);
}

#[test]
fn an_admin_changes_the_role_enabled_and_display_name_of_another_account() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let admin = server.admin();
    let id = Id::from_random([1; 16]).to_string();
    let path = format!("/api/v1/users/{id}");
    let (status, user) = server.call("PUT", &path, &admin, json!({"displayName": "Léa"}));
    assert_eq!((status, user["displayName"].as_str()), (200, Some("Léa")));
    let (status, user) = server.call(
        "PUT",
        &path,
        &admin,
        json!({"role": "admin", "enabled": false}),
    );
    assert_eq!(
        (status, user["role"].as_str(), user["enabled"].as_bool()),
        (200, Some("admin"), Some(false))
    );
    let file = server.file();
    assert_eq!(file.of("lea").role, Role::Admin);
    assert!(!file.of("lea").enabled);
    assert_eq!(file.of("lea").display_name, "Léa");
    // An empty body changes nothing; a bad one is 400; an unknown id is 404 before the body.
    assert_eq!(server.call("PUT", &path, &admin, json!({})).0, 200);
    let (status, body) = server.call("PUT", &path, &admin, json!({"role": "root"}));
    assert_eq!((status, error(&body)), (400, "Invalid field: role"));
    let (status, body) = server.call("PUT", &path, &admin, json!({"enabled": "yes"}));
    assert_eq!((status, error(&body)), (400, "Invalid field: enabled"));
    let ghost = format!("/api/v1/users/{GHOST}");
    for body in [json!({"displayName": "x"}), json!({"role": "root"})] {
        let (status, answer) = server.call("PUT", &ghost, &admin, body);
        assert_eq!((status, error(&answer)), (404, "User not found"));
    }
    let (status, answer) = server.call("PUT", "/api/v1/users/not-an-id", &admin, json!({}));
    assert_eq!((status, error(&answer)), (404, "User not found"));
}

#[test]
fn the_first_account_keeps_its_role_and_state_but_the_same_value_is_accepted() {
    let server = Server::new();
    let admin = server.admin();
    let path = format!("/api/v1/users/{OWNER}");
    let (status, answer) = server.call("PUT", &path, &admin, json!({"role": "standard"}));
    assert_eq!(
        (status, error(&answer)),
        (400, "Cannot change the first account")
    );
    // Its own disable is Sowel's earlier rule.
    let (status, answer) = server.call("PUT", &path, &admin, json!({"enabled": false}));
    assert_eq!(
        (status, error(&answer)),
        (400, "Cannot disable your own account")
    );
    let (status, user) = server.call(
        "PUT",
        &path,
        &admin,
        json!({"role": "admin", "enabled": true, "displayName": "Boss"}),
    );
    assert_eq!((status, user["displayName"].as_str()), (200, Some("Boss")));
    assert_eq!(lock(&server.home).account().unwrap().display_name, "Boss");
    assert!(lock(&server.home).auth_changed());
}

#[test]
fn a_delete_of_ones_own_account_the_first_account_and_another() {
    let server = Server::with_users(&[
        local(1, "lea", Role::Standard, true),
        local(2, "paul", Role::Admin, true),
    ]);
    let admin = server.admin();
    let own = format!("/api/v1/users/{OWNER}");
    let (status, body) = server.call("DELETE", &own, &admin, json!(null));
    assert_eq!(
        (status, error(&body)),
        (400, "Cannot delete your own account")
    );
    // Another administrator, logged in as the second one: the first account is not theirs.
    let paul = server.token("paul");
    let (status, body) = server.call("DELETE", &own, &paul, json!(null));
    assert_eq!(
        (status, error(&body)),
        (400, "Cannot change the first account")
    );
    let paul_path = format!("/api/v1/users/{}", Id::from_random([2; 16]));
    let (status, body) = server.call("DELETE", &paul_path, &paul, json!(null));
    assert_eq!(
        (status, error(&body)),
        (400, "Cannot delete your own account")
    );
    let lea = format!("/api/v1/users/{}", Id::from_random([1; 16]));
    assert_eq!(
        server.call("DELETE", &lea, &admin, json!(null)),
        (204, Value::Null)
    );
    assert_eq!(server.file().names(), ["paul"]);
    let (status, body) = server.call("DELETE", &lea, &admin, json!(null));
    assert_eq!((status, error(&body)), (404, "User not found"));
}

// ---- The login ----

#[test]
fn a_standard_user_logs_in_with_their_own_user() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let (status, body) = server.login("lea", PASSWORD);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["user"]["username"], "lea");
    assert_eq!(body["user"]["role"], "standard");
    assert_eq!(body["user"]["displayName"], "Name of lea");
    assert_eq!(body["user"]["enabled"], true);
    assert!(body["user"]["lastLoginAt"].as_str().unwrap().ends_with('Z'));
    assert_eq!(body["expiresIn"], 900);
    // The first account's last login is its own.
    let (_, admin) = server.login("admin", PASSWORD);
    assert_eq!(admin["user"]["role"], "admin");
}

#[test]
fn a_wrong_password_a_disabled_account_and_an_unknown_name_each_answer_their_own_status() {
    let server = Server::with_users(&[
        local(1, "lea", Role::Standard, true),
        local(2, "off", Role::Standard, false),
    ]);
    let (status, body) = server.login("lea", "wrong password!");
    assert_eq!((status, error(&body)), (401, "Invalid credentials"));
    // Disabled: 403 only after the password was right, and a wrong password does not say it.
    let (status, body) = server.login("off", PASSWORD);
    assert_eq!((status, error(&body)), (403, "Account disabled"));
    let (status, body) = server.login("off", "wrong password!");
    assert_eq!((status, error(&body)), (401, "Invalid credentials"));
    // An unknown name pays one hash, as a known one.
    let before = hashes_on_this_thread();
    let (status, body) = server.login("nobody", PASSWORD);
    assert_eq!((status, error(&body)), (401, "Invalid credentials"));
    assert_eq!(hashes_on_this_thread(), before + 1);
    let before = hashes_on_this_thread();
    server.login("lea", "wrong password!");
    assert_eq!(hashes_on_this_thread(), before + 1);
}

#[test]
fn every_login_counts_toward_the_ten_attempts_a_minute() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    for _ in 0..10 {
        assert_eq!(server.login("lea", "wrong password!").0, 401);
    }
    assert_eq!(server.login("lea", PASSWORD).0, 429);
}

#[test]
fn nine_logins_of_different_accounts_close_the_oldest_session() {
    let users: Vec<LocalUser> = (1..=7)
        .map(|n| local(n, &format!("user{n}"), Role::Standard, true))
        .collect();
    let server = Server::with_users(&users);
    let mut tokens = vec![server.admin()];
    for n in 1..=7 {
        tokens.push(server.token(&format!("user{n}")));
    }
    assert_eq!(tokens.len(), MAX_SESSIONS);
    assert!(tokens.iter().all(|t| server.is_live(t)));
    // The ninth login: the first account's session, the oldest, is closed.
    server.now.set(T0 + 1_000);
    let ninth = server.token("user3");
    assert!(!server.is_live(&tokens[0]), "the oldest is closed");
    assert!(tokens[1..].iter().all(|t| server.is_live(t)));
    assert!(server.is_live(&ninth));
}

#[test]
fn a_deleted_account_cannot_log_in_and_a_gone_account_ends_the_hash() {
    // While the hash of a login runs, the account is deleted: the third phase looks again.
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let admin = server.admin();
    let path = format!("/api/v1/users/{}", Id::from_random([1; 16]));
    let slot = Rc::new(RefCell::new(None));
    let seen = Rc::clone(&slot);
    let home = Arc::clone(&server.home);
    let files = server.files.clone();
    set_hash_hook(Some(Box::new(move || {
        if seen.borrow().is_some() {
            return;
        }
        *seen.borrow_mut() = Some(0);
        let other = Server {
            home: Arc::clone(&home),
            files: files.clone(),
            now: Cell::new(T0),
            random: RefCell::new(counter()),
        };
        let answer = other.call("DELETE", &path, &admin, json!(null));
        *seen.borrow_mut() = Some(answer.0);
    })));
    let (status, body) = server.login("lea", PASSWORD);
    set_hash_hook(None);
    assert_eq!(*slot.borrow(), Some(204));
    assert_eq!((status, error(&body)), (401, "Invalid credentials"));
}

// ---- The sessions carry the account ----

#[test]
fn a_role_change_a_disable_and_a_delete_close_the_accounts_sessions() {
    let server = Server::with_users(&[
        local(1, "lea", Role::Standard, true),
        local(2, "paul", Role::Standard, true),
        local(3, "zoe", Role::Standard, true),
    ]);
    let admin = server.admin();
    let ids: Vec<String> = (1..=3)
        .map(|n| Id::from_random([n; 16]).to_string())
        .collect();
    let tokens: Vec<String> = ["lea", "paul", "zoe"]
        .iter()
        .map(|n| server.token(n))
        .collect();
    let refresh = server.login("lea", PASSWORD).1["refreshToken"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(tokens.iter().all(|t| server.is_live(t)));
    // A role change.
    let path = format!("/api/v1/users/{}", ids[0]);
    assert_eq!(
        server
            .call("PUT", &path, &admin, json!({"role": "admin"}))
            .0,
        200
    );
    assert!(!server.is_live(&tokens[0]), "role change");
    let (status, _) = server.send(
        "POST",
        "/api/v1/auth/refresh",
        None,
        &json!({"refreshToken": refresh}).to_string(),
    );
    assert_eq!(status, 401, "its refresh token ended with it");
    // A disable, then the next request is 401 and the login is 403.
    let path = format!("/api/v1/users/{}", ids[1]);
    assert_eq!(
        server
            .call("PUT", &path, &admin, json!({"enabled": false}))
            .0,
        200
    );
    assert!(!server.is_live(&tokens[1]), "disable");
    assert_eq!(server.login("paul", PASSWORD).0, 403);
    // A delete.
    let path = format!("/api/v1/users/{}", ids[2]);
    assert_eq!(server.call("DELETE", &path, &admin, json!(null)).0, 204);
    assert!(!server.is_live(&tokens[2]), "delete");
    // The same value, or a name, ends nothing.
    let other = server.token("lea");
    let path = format!("/api/v1/users/{}", ids[0]);
    server.call(
        "PUT",
        &path,
        &admin,
        json!({"role": "admin", "displayName": "L"}),
    );
    assert!(server.is_live(&other));
    assert!(server.is_live(&admin));
}

#[test]
fn a_password_change_closes_the_accounts_sessions_but_the_new_one() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let first = server.token("lea");
    let second = server.token("lea");
    let other = server.admin();
    let (status, body) = server.call(
        "PUT",
        "/api/v1/me/password",
        &first,
        json!({"currentPassword": PASSWORD, "newPassword": "another long password"}),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["success"], true);
    assert_eq!(body["user"]["username"], "lea");
    assert_eq!(body["expiresIn"], 900);
    let fresh = body["accessToken"].as_str().unwrap();
    assert!(!server.is_live(&first) && !server.is_live(&second));
    assert!(server.is_live(fresh), "the session the answer carries");
    assert!(server.is_live(&other), "another account's session stays");
    // The new password logs in, the old one does not.
    assert_eq!(server.login("lea", "another long password").0, 200);
    assert_eq!(server.login("lea", PASSWORD).0, 401);
    assert!(
        PasswordHash::new(
            "another long password",
            server.file().of("lea").password.salt
        )
        .hash
        .iter()
        .eq(server.file().of("lea").password.hash.iter())
    );
}

#[test]
fn a_refresh_answers_the_sessions_own_user() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let (_, login) = server.login("lea", PASSWORD);
    let (status, body) = server.send(
        "POST",
        "/api/v1/auth/refresh",
        None,
        &json!({"refreshToken": login["refreshToken"]}).to_string(),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["user"]["username"], "lea");
    assert_eq!(body["user"]["role"], "standard");
    assert_eq!(body["user"]["id"], login["user"]["id"]);
    // The first account's refresh answers the first account.
    let (_, admin) = server.login("admin", PASSWORD);
    let (_, body) = server.send(
        "POST",
        "/api/v1/auth/refresh",
        None,
        &json!({"refreshToken": admin["refreshToken"]}).to_string(),
    );
    assert_eq!(
        (
            body["user"]["username"].as_str(),
            body["user"]["role"].as_str()
        ),
        (Some("admin"), Some("admin"))
    );
}

// ---- The gate ----

#[test]
fn a_standard_session_passes_the_gate_on_each_allow_listed_write() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    let writes = [
        ("POST", format!("/api/v1/equipments/{GHOST}/orders/state")),
        ("POST", format!("/api/v1/zones/{GHOST}/orders/state")),
        ("POST", format!("/api/v1/modes/{GHOST}/activate")),
        ("POST", format!("/api/v1/modes/{GHOST}/deactivate")),
        (
            "POST",
            format!("/api/v1/modes/{GHOST}/apply-to-zone/{GHOST}"),
        ),
        ("POST", format!("/api/v1/recipe-instances/{GHOST}/actions")),
        ("PUT", "/api/v1/me".to_string()),
        ("PUT", "/api/v1/me/preferences".to_string()),
        ("PUT", "/api/v1/me/password".to_string()),
        ("POST", "/api/v1/auth/logout".to_string()),
    ];
    for (method, path) in writes {
        let (status, body) = server.call(method, &path, &lea, json!({}));
        assert_ne!(error(&body), ADMIN_ONLY, "{method} {path}: {status}");
        assert_ne!(status, 403, "{method} {path}");
    }
}

#[test]
fn a_standard_session_is_403_on_every_other_write() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    let writes = [
        ("POST", "/api/v1/zones".to_string()),
        ("PUT", "/api/v1/settings".to_string()),
        ("POST", "/api/v1/dashboard/widgets".to_string()),
        ("POST", "/api/v1/recipe-instances".to_string()),
        ("PUT", format!("/api/v1/zones/{GHOST}")),
        ("DELETE", format!("/api/v1/equipments/{GHOST}")),
        ("POST", format!("/api/v1/recipe-instances/{GHOST}/enable")),
        ("POST", format!("/api/v1/modes/{GHOST}/impacts")),
        ("POST", "/api/v1/users".to_string()),
        ("PUT", format!("/api/v1/users/{GHOST}")),
        ("DELETE", format!("/api/v1/users/{GHOST}")),
        ("POST", "/api/v1/system/restart".to_string()),
        ("POST", "/api/v1/system/factory-reset".to_string()),
        ("POST", "/api/v1/backup".to_string()),
        ("PATCH", format!("/api/v1/dashboard/widgets/{GHOST}")),
        ("PUT", "/api/v1/me/other".to_string()),
    ];
    for (method, path) in writes {
        let (status, body) = server.call(method, &path, &lea, json!({}));
        assert_eq!((status, error(&body)), (403, ADMIN_ONLY), "{method} {path}");
    }
    assert!(
        server
            .files
            .text(USERS_FILE)
            .is_some_and(|t| !t.contains("\"zoe\""))
    );
}

#[test]
fn a_standard_session_reads_the_home_but_not_the_admin_reads() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    let admin = server.admin();
    for path in [
        "/api/v1/users",
        "/api/v1/backup",
        "/api/v1/settings",
        "/api/v1/system/resources",
        "/api/v1/system/supervisor",
        "/api/v1/system/health",
        "/api/v1/integrations/solite/permit-join",
    ] {
        let (status, body) = server.get(path, &lea);
        assert_eq!((status, error(&body)), (403, ADMIN_ONLY), "{path}");
        let (status, _) = server.get(path, &admin);
        assert_ne!(status, 403, "{path} for the administrator");
    }
    for path in [
        "/api/v1/system/sowel",
        "/api/v1/zones",
        "/api/v1/equipments",
        "/api/v1/modes",
        "/api/v1/dashboard/widgets",
        "/api/v1/settings/timezones",
        "/api/v1/me",
    ] {
        assert_eq!(server.get(path, &lea).0, 200, "{path}");
    }
}

#[test]
fn sowels_token_is_a_standard_session_and_has_no_account() {
    let server = Server::new();
    let token = format!("{TOKEN_PREFIX}test-token");
    lock(&server.home).load_sowel_link(Some(SowelLink {
        token_hash: hash_token(&token),
        name: "Sowel".into(),
        url: None,
        attached_at: T0,
        account_id: first_id(),
    }));
    let (status, body) = server.get("/api/v1/users", &token);
    assert_eq!((status, error(&body)), (403, ADMIN_ONLY));
    let (status, body) = server.call("POST", "/api/v1/zones", &token, json!({"name": "Garage"}));
    assert_eq!((status, error(&body)), (403, ADMIN_ONLY));
    assert_eq!(server.get("/api/v1/zones", &token).0, 200);
    let (status, body) = server.get("/api/v1/me", &token);
    assert_eq!((status, error(&body)), (401, "Not authenticated"));
}

#[test]
fn a_standard_session_never_gets_sowels_detach() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    let (status, body) = server.call("DELETE", "/api/v1/system/sowel", &lea, json!({}));
    assert_eq!((status, error(&body)), (403, ADMIN_ONLY));
}

#[test]
fn a_standard_session_never_says_what_a_sensor_measures() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let path = "/api/v1/equipments/x/data-bindings/y";
    let body = json!({"category": "temperature_other"});
    let lea = server.token("lea");
    let (status, answer) = server.call("PATCH", path, &lea, body.clone());
    assert_eq!((status, error(&answer)), (403, ADMIN_ONLY));
    // The same request of the administrator reaches the route.
    let admin = server.admin();
    let (status, answer) = server.call("PATCH", path, &admin, body);
    assert_eq!((status, error(&answer)), (404, "DataBinding not found"));
}

// ---- /me ----

#[test]
fn me_answers_updates_and_keeps_the_own_account() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    let (status, me) = server.get("/api/v1/me", &lea);
    assert_eq!(
        (status, me["username"].as_str(), me["role"].as_str()),
        (200, Some("lea"), Some("standard"))
    );
    let (status, me) = server.call("PUT", "/api/v1/me", &lea, json!({"displayName": "Léa D."}));
    assert_eq!((status, me["displayName"].as_str()), (200, Some("Léa D.")));
    assert_eq!(server.file().of("lea").display_name, "Léa D.");
    let (status, body) = server.call("PUT", "/api/v1/me", &lea, json!({"displayName": ""}));
    assert_eq!((status, error(&body)), (400, "Invalid field: displayName"));
    let (status, body) = server.call("PUT", "/api/v1/me", &lea, json!({}));
    assert_eq!((status, error(&body)), (400, "Missing field: displayName"));
    // The role is never the caller's to change through /me.
    let (_, me) = server.call(
        "PUT",
        "/api/v1/me",
        &lea,
        json!({"displayName": "L", "role": "admin"}),
    );
    assert_eq!(me["role"], "standard");
}

#[test]
fn preferences_keep_fr_and_en_refuse_other_languages_and_drop_other_keys() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    let (status, me) = server.call(
        "PUT",
        "/api/v1/me/preferences",
        &lea,
        json!({"preferences": {"language": "en"}}),
    );
    assert_eq!(
        (status, me["preferences"].clone()),
        (200, json!({"language": "en"}))
    );
    assert_eq!(server.file().of("lea").language, Language::En);
    let (status, body) = server.call(
        "PUT",
        "/api/v1/me/preferences",
        &lea,
        json!({"preferences": {"language": "de"}}),
    );
    assert_eq!((status, error(&body)), (400, "Invalid field: language"));
    let (status, me) = server.call(
        "PUT",
        "/api/v1/me/preferences",
        &lea,
        json!({"preferences": {"language": "fr", "theme": "dark", "defaultZoneId": "x"}}),
    );
    assert_eq!(
        (status, me["preferences"].clone()),
        (200, json!({"language": "fr"}))
    );
    assert!(!server.files.text(USERS_FILE).unwrap().contains("theme"));
    let (status, body) = server.call("PUT", "/api/v1/me/preferences", &lea, json!({}));
    assert_eq!((status, error(&body)), (400, "Missing field: preferences"));
}

#[test]
fn preferences_with_a_theme_store_the_language_and_ignore_the_theme() {
    // Sowel's interface sends `{...preferences, theme}` and `{...preferences, language}` (spec 078).
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    let (status, me) = server.call(
        "PUT",
        "/api/v1/me/preferences",
        &lea,
        json!({"preferences": {"language": "en", "theme": "dark"}}),
    );
    assert_eq!(
        (status, me["preferences"].clone()),
        (200, json!({"language": "en"}))
    );
    assert_eq!(server.file().of("lea").language, Language::En);
    assert!(!server.files.text(USERS_FILE).unwrap().contains("theme"));
}

#[test]
fn the_password_change_checks_the_current_password_and_the_new_ones_bounds() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    let (status, body) = server.call(
        "PUT",
        "/api/v1/me/password",
        &lea,
        json!({"currentPassword": "not the password", "newPassword": "another long password"}),
    );
    assert_eq!(
        (status, error(&body)),
        (401, "Current password is incorrect")
    );
    let (status, body) = server.call(
        "PUT",
        "/api/v1/me/password",
        &lea,
        json!({"currentPassword": PASSWORD, "newPassword": "short"}),
    );
    assert_eq!((status, error(&body)), (400, "Invalid field: newPassword"));
    assert!(server.is_live(&lea), "a refusal ends nothing");
    // A wrong current password pays one hash, a right one two.
    let before = hashes_on_this_thread();
    server.call(
        "PUT",
        "/api/v1/me/password",
        &lea,
        json!({"currentPassword": "not the password", "newPassword": "another long password"}),
    );
    assert_eq!(hashes_on_this_thread(), before + 1);
    let before = hashes_on_this_thread();
    let (status, _) = server.call(
        "PUT",
        "/api/v1/me/password",
        &lea,
        json!({"currentPassword": PASSWORD, "newPassword": "another long password"}),
    );
    assert_eq!(status, 200);
    assert_eq!(hashes_on_this_thread(), before + 2);
}

#[test]
fn the_first_accounts_me_writes_auth_json_through_the_saver_not_users_json() {
    let server = Server::new();
    let admin = server.admin();
    let (status, me) = server.call("PUT", "/api/v1/me", &admin, json!({"displayName": "Boss"}));
    assert_eq!((status, me["displayName"].as_str()), (200, Some("Boss")));
    let (status, me) = server.call(
        "PUT",
        "/api/v1/me/preferences",
        &admin,
        json!({"preferences": {"language": "fr"}}),
    );
    assert_eq!(
        (status, me["preferences"].clone()),
        (200, json!({"language": "fr"}))
    );
    {
        let home = lock(&server.home);
        assert!(home.auth_changed(), "marked for the saver");
        let auth: Value = serde_json::from_str(&home.auth_json()).unwrap();
        assert_eq!(auth["user"]["displayName"], "Boss");
        assert_eq!(auth["user"]["language"], "fr");
    }
    let (status, _) = server.call(
        "PUT",
        "/api/v1/me/password",
        &admin,
        json!({"currentPassword": PASSWORD, "newPassword": "another long password"}),
    );
    assert_eq!(status, 200);
    assert!(
        lock(&server.home)
            .account()
            .unwrap()
            .password
            .verify("another long password"),
        "the new hash is the account's"
    );
    assert!(
        server.files.text(USERS_FILE).is_none(),
        "users.json is not made for it"
    );
}

// ---- users.json ----

#[test]
fn a_corrupt_users_file_keeps_the_first_account_and_refuses_the_writes_whole() {
    let server = Server::new();
    server.files.put(USERS_FILE, "{ this is not json");
    let admin = server.admin();
    assert_eq!(
        server.login("lea", PASSWORD).0,
        401,
        "no other account logs in"
    );
    for (method, path, body) in [
        (
            "POST",
            "/api/v1/users".to_string(),
            json!({"username": "lea", "password": PASSWORD, "displayName": "Lea"}),
        ),
        (
            "PUT",
            format!("/api/v1/users/{}", Id::from_random([1; 16])),
            json!({"displayName": "x"}),
        ),
        (
            "DELETE",
            format!("/api/v1/users/{}", Id::from_random([1; 16])),
            json!(null),
        ),
    ] {
        let (status, answer) = server.call(method, &path, &admin, body);
        assert_eq!(
            (status, error(&answer)),
            (500, "Users file unreadable"),
            "{method}"
        );
    }
    assert_eq!(
        server.files.text(USERS_FILE).unwrap(),
        "{ this is not json",
        "never overwritten"
    );
    // The list is the first account alone; the first account's own routes still work.
    let (status, list) = server.get("/api/v1/users", &admin);
    assert_eq!((status, list.as_array().unwrap().len()), (200, 1));
    assert_eq!(
        server
            .call("PUT", "/api/v1/me", &admin, json!({"displayName": "B"}))
            .0,
        200
    );
}

#[test]
fn a_users_file_past_4_kib_is_refused_like_a_corrupt_one() {
    let server = Server::new();
    let mut text = users_text(&[local(1, "lea", Role::Standard, true)]);
    text.insert_str(text.len() - 2, &" ".repeat(MAX_USERS_FILE_BYTES));
    assert!(text.len() > MAX_USERS_FILE_BYTES && text.len() <= 2 * MAX_USERS_FILE_BYTES);
    server.files.put(USERS_FILE, &text);
    let admin = server.admin();
    assert_eq!(server.login("lea", PASSWORD).0, 401);
    let (status, body) = create(&server, &admin, "paul", None);
    assert_eq!((status, error(&body)), (500, "Users file unreadable"));
    assert_eq!(server.files.text(USERS_FILE).unwrap(), text);
}

#[test]
fn a_users_file_of_another_first_account_is_removed_at_load_and_ignored_before() {
    let files = SharedFiles::default();
    let ours = solite_core::auth::to_file_json(Some(&first_account()));
    files.put("auth.json", &ours);
    let foreign = users_parts(
        Id::from_random([42; 16]),
        &[local(1, "old", Role::Standard, true)],
    )
    .concat();
    files.put(USERS_FILE, &foreign);
    let home = load_home(&files, T0).unwrap();
    assert!(files.text(USERS_FILE).is_none(), "removed at load");
    assert_eq!(home.list_users().len(), 1);
    // Ignored too when it is not removed (a storage that cannot): the login does not see it.
    let mut home = Home::new(T0);
    home.load_auth(Some(first_account()));
    let server_files = SharedFiles::default();
    server_files.put(USERS_FILE, &foreign);
    home.set_impact_storage(Arc::new(server_files));
    assert_eq!(home.list_users().len(), 1);
    assert!(home.login_target("old").is_none());
    // The file of this first account stays.
    let files = SharedFiles::default();
    files.put("auth.json", &ours);
    files.put(
        USERS_FILE,
        &users_text(&[local(1, "lea", Role::Standard, true)]),
    );
    let home = load_home(&files, T0).unwrap();
    assert!(files.text(USERS_FILE).is_some());
    assert!(
        home.login_target("lea").is_none(),
        "no storage handle given yet"
    );
}

#[test]
fn the_factory_reset_removes_users_json_and_every_session() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    assert!(server.files.text(USERS_FILE).is_some());
    lock(&server.home).factory_reset(T0).unwrap();
    assert!(server.files.text(USERS_FILE).is_none());
    assert!(!server.is_live(&lea));
    assert!(lock(&server.home).setup_required());
}

#[test]
fn the_factory_reset_removes_device_values_json() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    server
        .files
        .put("device-values.json", r#"{"version":1,"devices":[]}"#);
    lock(&server.home).factory_reset(T0).unwrap();
    assert!(server.files.text("device-values.json").is_none());
}

#[test]
fn a_write_while_a_backup_reads_the_files_is_409() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let admin = server.admin();
    let ticket = lock(&server.home).backup_state().begin(false).unwrap();
    assert!(ticket.hold_for_export());
    let before = server.files.text(USERS_FILE).unwrap();
    let (status, body) = create(&server, &admin, "paul", None);
    assert_eq!(
        (status, error(&body)),
        (409, "A backup is running, try again")
    );
    let path = format!("/api/v1/users/{}", Id::from_random([1; 16]));
    assert_eq!(
        server
            .call("PUT", &path, &admin, json!({"role": "admin"}))
            .0,
        409
    );
    assert_eq!(server.call("DELETE", &path, &admin, json!(null)).0, 409);
    assert_eq!(server.files.text(USERS_FILE).unwrap(), before);
    drop(ticket);
    assert_eq!(create(&server, &admin, "paul", None).0, 201);
}

#[test]
fn in_safe_mode_the_me_and_users_writes_are_503() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let admin = server.admin();
    lock(&server.home).set_supervision(Status {
        mode: Mode::Safe,
        boot_cause: "panic",
        last_incident: Some("panic"),
        restarts_last_hour: 3,
        restarts_last_day: 3,
    });
    for (method, path, body) in [
        ("PUT", "/api/v1/me".to_string(), json!({"displayName": "x"})),
        (
            "POST",
            "/api/v1/users".to_string(),
            json!({"username": "p", "password": PASSWORD, "displayName": "P"}),
        ),
        ("PUT", format!("/api/v1/users/{GHOST}"), json!({})),
    ] {
        let (status, answer) = server.call(method, &path, &admin, body);
        assert_eq!(status, 503, "{method} {path}: {answer}");
    }
    assert_eq!(server.get("/api/v1/users", &admin).0, 200, "reads stay");
}

#[test]
fn two_creates_of_the_same_name_the_second_phase_three_after_the_first_is_409() {
    let server = Server::new();
    let admin = server.admin();
    let slot: Rc<RefCell<Option<(u16, Value)>>> = Rc::new(RefCell::new(None));
    let seen = Rc::clone(&slot);
    let home = Arc::clone(&server.home);
    let files = server.files.clone();
    let token = admin.clone();
    set_hash_hook(Some(Box::new(move || {
        if seen.borrow().is_some() {
            return;
        }
        *seen.borrow_mut() = Some((0, Value::Null));
        let other = Server {
            home: Arc::clone(&home),
            files: files.clone(),
            now: Cell::new(T0),
            random: RefCell::new(counter()),
        };
        let answer = create(&other, &token, "lea", None);
        *seen.borrow_mut() = Some(answer);
    })));
    let (status, body) = create(&server, &admin, "lea", None);
    set_hash_hook(None);
    let (nested, _) = slot.borrow().clone().unwrap();
    // The nested one ran whole first; the outer one finishes second and is refused.
    assert_eq!(nested, 201);
    assert_eq!((status, error(&body)), (409, "Username already exists"));
    assert_eq!(server.file().names(), ["lea"]);
}

#[test]
fn the_home_is_not_locked_while_a_new_users_password_is_hashed() {
    let server = Server::new();
    let admin = server.admin();
    let free = Rc::new(Cell::new(None));
    let seen = Rc::clone(&free);
    let home = Arc::clone(&server.home);
    set_hash_hook(Some(Box::new(move || {
        seen.set(Some(home.try_lock().is_ok()));
    })));
    assert_eq!(create(&server, &admin, "lea", None).0, 201);
    set_hash_hook(None);
    assert_eq!(free.get(), Some(true));
}

// ---- Review fixes ----

#[test]
fn nobody_disables_their_own_account_in_sowels_order() {
    let server = Server::with_users(&[local(2, "paul", Role::Admin, true)]);
    let admin = server.admin();
    let paul = server.token("paul");
    let own = |n: u8| format!("/api/v1/users/{}", Id::from_random([n; 16]));
    let off = json!({"enabled": false});
    // Another administrator's own account: 400, nothing changed, the session lives.
    let (status, body) = server.call("PUT", &own(2), &paul, off.clone());
    assert_eq!(
        (status, error(&body)),
        (400, "Cannot disable your own account")
    );
    assert!(server.file().of("paul").enabled && server.is_live(&paul));
    // The first account disabling itself gets the same text, before "Cannot change the first
    // account", which another administrator gets.
    let first = format!("/api/v1/users/{OWNER}");
    let (status, body) = server.call("PUT", &first, &admin, off.clone());
    assert_eq!(
        (status, error(&body)),
        (400, "Cannot disable your own account")
    );
    let (status, body) = server.call("PUT", &first, &paul, off.clone());
    assert_eq!(
        (status, error(&body)),
        (400, "Cannot change the first account")
    );
    // Enabling oneself is allowed; an unknown id is 404 first.
    assert_eq!(
        server
            .call("PUT", &own(2), &paul, json!({"enabled": true}))
            .0,
        200
    );
    let (status, body) = server.call("PUT", &format!("/api/v1/users/{GHOST}"), &paul, off);
    assert_eq!((status, error(&body)), (404, "User not found"));
}

/// Runs `action` once, from inside the first hash of the request being made, on a second handle
/// of the same home (the phases of a request interleaved with another).
fn during_the_hash(server: &Server, action: impl Fn(&Server) + 'static) -> Rc<Cell<bool>> {
    let seen = Rc::new(Cell::new(false));
    let flag = Rc::clone(&seen);
    let (home, files) = (Arc::clone(&server.home), server.files.clone());
    set_hash_hook(Some(Box::new(move || {
        if flag.replace(true) {
            return;
        }
        action(&Server {
            home: Arc::clone(&home),
            files: files.clone(),
            now: Cell::new(T0),
            random: RefCell::new(counter()),
        });
    })));
    seen
}

#[test]
fn a_login_whose_password_was_changed_while_it_hashed_is_refused() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let lea = server.token("lea");
    // The login took the old record in phase 1; the change lands before its phase 3.
    let seen = during_the_hash(&server, move |other| {
        let answer = other.call(
            "PUT",
            "/api/v1/me/password",
            &lea,
            json!({"currentPassword": PASSWORD, "newPassword": "another long password"}),
        );
        assert_eq!(answer.0, 200);
    });
    let (status, body) = server.login("lea", PASSWORD);
    set_hash_hook(None);
    assert!(seen.get());
    assert_eq!((status, error(&body)), (401, "Invalid credentials"));
}

#[test]
fn a_password_change_of_an_account_disabled_while_it_hashed_writes_nothing() {
    let server = Server::with_users(&[local(1, "lea", Role::Standard, true)]);
    let admin = server.admin();
    let lea = server.token("lea");
    let path = format!("/api/v1/users/{}", Id::from_random([1; 16]));
    let seen = during_the_hash(&server, move |other| {
        let answer = other.call("PUT", &path, &admin, json!({"enabled": false}));
        assert_eq!(answer.0, 200);
    });
    let (status, _) = server.call(
        "PUT",
        "/api/v1/me/password",
        &lea,
        json!({"currentPassword": PASSWORD, "newPassword": "another long password"}),
    );
    set_hash_hook(None);
    assert!(seen.get());
    assert_eq!(status, 401);
    let after = server.file();
    assert!(!after.of("lea").enabled, "only the disable was written");
    assert!(
        PasswordHash::new(PASSWORD, after.of("lea").password.salt)
            .hash
            .iter()
            .eq(after.of("lea").password.hash.iter()),
        "the old password record stays"
    );
}

#[test]
fn the_end_of_an_accounts_sessions_closes_its_live_connections_and_no_other() {
    let server = Server::with_users(&[
        local(1, "lea", Role::Standard, true),
        local(2, "paul", Role::Standard, true),
    ]);
    let admin = server.admin();
    let hub = lock(&server.home).live();
    let connect = |name: &str, n: u8| {
        let token = server.token(name);
        let account = lock(&server.home).session_account(&token, T0);
        assert_eq!(account, Some(Id::from_random([n; 16])));
        let client = hub.connect().unwrap();
        hub.mark_account(client, account.unwrap());
        client
    };
    let lea_path = format!("/api/v1/users/{}", Id::from_random([1; 16]));
    let (lea, paul, page) = (
        connect("lea", 1),
        connect("paul", 2),
        hub.connect().unwrap(),
    );
    // A name change closes nothing; a disable closes Lea's connection alone.
    server.call("PUT", &lea_path, &admin, json!({"displayName": "L"}));
    assert_eq!(hub.close_request(lea), None);
    server.call("PUT", &lea_path, &admin, json!({"enabled": false}));
    assert_eq!(hub.close_request(lea), Some(4001));
    assert_eq!(
        (hub.close_request(paul), hub.close_request(page)),
        (None, None)
    );
    // A password change closes its own account's connection.
    let paul_token = server.token("paul");
    server.call(
        "PUT",
        "/api/v1/me/password",
        &paul_token,
        json!({"currentPassword": PASSWORD, "newPassword": "another long password"}),
    );
    assert_eq!(hub.close_request(paul), Some(4001));
}

#[test]
fn a_role_change_and_a_delete_close_the_accounts_live_connections() {
    let server = Server::with_users(&[local(3, "zoe", Role::Standard, true)]);
    let admin = server.admin();
    let hub = lock(&server.home).live();
    let path = format!("/api/v1/users/{}", Id::from_random([3; 16]));
    let client = hub.connect().unwrap();
    hub.mark_account(client, Id::from_random([3; 16]));
    server.call("PUT", &path, &admin, json!({"role": "admin"}));
    assert_eq!(hub.close_request(client), Some(4001));
    let again = hub.connect().unwrap();
    hub.mark_account(again, Id::from_random([3; 16]));
    server.call("DELETE", &path, &admin, json!(null));
    assert_eq!(hub.close_request(again), Some(4001));
}

#[test]
fn a_users_file_past_its_read_cap_is_never_overwritten() {
    let server = Server::new();
    let mut text = users_text(&[local(1, "lea", Role::Standard, true)]);
    text.insert_str(text.len() - 2, &" ".repeat(2 * MAX_USERS_FILE_BYTES));
    assert!(text.len() > 2 * MAX_USERS_FILE_BYTES);
    server.files.put(USERS_FILE, &text);
    let admin = server.admin();
    let (status, body) = create(&server, &admin, "paul", None);
    assert_eq!((status, error(&body)), (500, "Users file unreadable"));
    assert_eq!(server.files.text(USERS_FILE).unwrap(), text);
    assert_eq!(server.login("lea", PASSWORD).0, 401);
}

#[test]
fn a_users_file_with_fields_this_release_does_not_know_is_read_and_rewritten_without_them() {
    let server = Server::new();
    let mut doc: Value =
        serde_json::from_str(&users_text(&[local(1, "lea", Role::Standard, true)])).unwrap();
    doc["firstPreferences"] = json!({"theme": "dark"});
    doc["users"][0]["theme"] = json!("dark");
    doc["users"][0]["preferences"]["theme"] = json!("dark");
    server.files.put(USERS_FILE, &doc.to_string());
    let admin = server.admin();
    assert_eq!(server.login("lea", PASSWORD).0, 200, "the account logs in");
    assert_eq!(create(&server, &admin, "paul", None).0, 201);
    // The write keeps the accounts and drops what it does not know.
    let text = server.files.text(USERS_FILE).unwrap();
    assert_eq!(server.file().names(), ["lea", "paul"]);
    assert!(!text.contains("theme") && !text.contains("firstPreferences"));
}
