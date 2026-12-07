//! `/users` and `/me` (Sowel's `src/api/routes/users.ts` and `me.ts`, spec 077), and Sowel's role
//! gate (`src/auth/auth-middleware.ts`: `STANDARD_WRITE_ALLOWLIST`, `requireAdmin`) cut to the
//! routes the box serves. Unknown fields of a body are ignored, as Sowel's routes do. The two
//! routes that hash a password (`POST /users`, `PUT /me/password`) work in three phases, as the
//! login: checks under the lock, the hash with none, the end under the lock again (spec 029).

use serde_json::{Value, json};

use super::auth::{Access, required_string};
use super::input::{self, Fields};
use super::{PREFIX, Request, Response, error, failure, json, method_not_allowed, no_content};
use crate::auth::{
    Identity, Language, MAX_PASSWORD_BYTES, PasswordHash, Role, ct_eq, display_name_ok,
    password_ok, pbkdf2_sha256, username_ok,
};
use crate::devices::{Id, Random};
use crate::failure::{Failure, Outcome};
use crate::home::{Home, NewUser, UserPatch};

/// True for the paths of this module: `/users...` and `/me...`.
pub(super) fn is_users_path(segments: &[&str]) -> bool {
    matches!(segments.first(), Some(&("users" | "me")))
}

fn admin_required() -> Response {
    error(403, "Admin access required")
}

/// Sowel's role gate for a `standard` session, after the token check and before any body is read:
/// a write passes only on Sowel's allow-list, cut to the routes the box serves; the admin reads
/// are refused (`/users`, `/backup`, `GET /settings` as Sowel's; the resources, the supervisor and
/// the pairing window by decision D105). `None`: the request may go on. An administrator is never
/// refused here; Sowel's token is a standard session plus its detach (decision D125).
pub(super) fn standard_refusal(identity: &Identity, request: &Request) -> Option<Response> {
    if matches!(
        identity,
        Identity::Account {
            role: Role::Admin,
            ..
        }
    ) {
        return None;
    }
    let path = request.path.split(['?', '#']).next().unwrap_or("");
    let rest = path
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_prefix('/'))?;
    let segments: Vec<&str> = rest.split('/').collect();
    let refused = match request.method {
        "POST" | "PUT" | "PATCH" | "DELETE" => {
            !(standard_write_allowed(request.method, &segments)
                || (matches!(identity, Identity::Sowel)
                    && sowel_own_write(request.method, &segments)))
        }
        _ => admin_read(&segments, request.method),
    };
    refused.then(admin_required)
}

/// Sowel's `STANDARD_WRITE_ALLOWLIST`, the routes the box serves: an order, a zone order, a mode
/// switched on or off or applied to a zone, a recipe action, the caller's own account, the logout.
fn standard_write_allowed(method: &str, segments: &[&str]) -> bool {
    matches!(
        (method, segments),
        ("POST", ["equipments", _, "orders", _])
            | ("POST", ["zones", _, "orders", _])
            | ("POST", ["modes", _, "activate" | "deactivate"])
            | ("POST", ["modes", _, "apply-to-zone", _])
            | ("POST", ["recipe-instances", _, "actions"])
            | ("PUT", ["me"] | ["me", "preferences"] | ["me", "password"])
            | ("POST", ["auth", "logout"])
    )
}

/// The one write that only Sowel's token has beyond a standard session: its own detach.
fn sowel_own_write(method: &str, segments: &[&str]) -> bool {
    matches!((method, segments), ("DELETE", ["system", "sowel"]))
}

/// The reads only an administrator makes.
fn admin_read(segments: &[&str], method: &str) -> bool {
    match segments {
        ["users", ..] | ["backup", ..] => true,
        ["settings"] => method == "GET",
        ["system", "resources" | "supervisor" | "health"] => method == "GET",
        ["integrations", "solite", "permit-join"] => method == "GET",
        _ => false,
    }
}

/// The routes of `/users` and `/me`. `who` is the request's identity: `None` for the plain
/// handler, which has no gate and acts as the first account.
pub(super) fn route(
    access: &mut Access,
    who: Option<&Identity>,
    segments: &[&str],
    request: &Request,
    now: u64,
    random: Random,
) -> Response {
    let body = request.body;
    match (segments, request.method) {
        (["users"], "GET") => access.with(|home| json(200, &home.list_users())),
        (["users"], "POST") => create(access, body, now, random),
        (["users"], _) => method_not_allowed(),
        (["users", id], "PUT") => access.with(|home| update(home, caller_of(who), id, body)),
        (["users", id], "DELETE") => {
            access.with(|home| match home.delete_user(caller_of(who), id) {
                Ok(()) => no_content(),
                Err(e) => failure(&e),
            })
        }
        (["users", _], _) => method_not_allowed(),
        (["me"], "GET") => me(access, who, |home, id| {
            home.user_by_id(&id).ok_or_else(user_not_found)
        }),
        (["me"], "PUT") => me(access, who, |home, id| {
            let name = display_name_field(body)?;
            home.update_user(
                Some(id),
                &id.to_string(),
                UserPatch {
                    display_name: Some(name),
                    ..UserPatch::default()
                },
            )
        }),
        (["me", "preferences"], "PUT") => {
            me(access, who, |home, id| match preferences_field(body)? {
                Some(language) => home.set_language(&id, language),
                None => home.user_by_id(&id).ok_or_else(user_not_found),
            })
        }
        (["me", "password"], "PUT") => change_password(access, who, body, now, random),
        (["me"], _) | (["me", "preferences" | "password"], _) => method_not_allowed(),
        _ => error(404, "Not found"),
    }
}

fn user_not_found() -> Failure {
    Failure::new(404, "User not found")
}

/// Runs a `/me` route for the request's account: the plain handler acts as the first account, a
/// session as its own, Sowel's token has none (401).
fn me(
    access: &mut Access,
    who: Option<&Identity>,
    run: impl FnOnce(&mut Home, Id) -> Outcome<crate::auth::User>,
) -> Response {
    access.with(|home| {
        let Some(id) = caller_account(home, who) else {
            return error(401, "Not authenticated");
        };
        match run(home, id) {
            Ok(user) => json(200, &user),
            Err(e) => failure(&e),
        }
    })
}

fn caller_account(home: &Home, who: Option<&Identity>) -> Option<Id> {
    match who {
        None => home.first_account_id(),
        Some(Identity::Account { id, .. }) => Some(*id),
        Some(Identity::Sowel) => None,
    }
}

// ---- Bodies ----

fn display_name_field(body: &[u8]) -> Outcome<String> {
    let fields = input::object(body)?;
    let name = required_string(&fields, "displayName")?;
    if !display_name_ok(&name) {
        return Err(input::invalid_field("displayName"));
    }
    Ok(name)
}

/// The language of `{preferences: {language}}`, `None` when the object has none (other keys are
/// dropped).
fn preferences_field(body: &[u8]) -> Outcome<Option<Language>> {
    let fields = input::object(body)?;
    let Some(preferences) = fields.get("preferences") else {
        return Err(input::missing_field("preferences"));
    };
    let Value::Object(preferences) = preferences else {
        return Err(input::invalid_field("preferences"));
    };
    match preferences.get("language") {
        None => Ok(None),
        Some(Value::String(text)) => Language::parse(text)
            .map(Some)
            .ok_or_else(|| input::invalid_field("language")),
        Some(_) => Err(input::invalid_field("language")),
    }
}

// ---- POST /users ----

struct Draft {
    username: String,
    display_name: String,
    role: Role,
    password: String,
}

fn draft(fields: &Fields) -> Outcome<Draft> {
    let username = required_string(fields, "username")?;
    if !username_ok(&username) {
        return Err(input::invalid_field("username"));
    }
    let password = required_string(fields, "password")?;
    if !password_ok(&password) {
        return Err(input::invalid_field("password"));
    }
    let display_name = required_string(fields, "displayName")?;
    if !display_name_ok(&display_name) {
        return Err(input::invalid_field("displayName"));
    }
    let role = match input::string(fields, "role")? {
        None => Role::Standard,
        Some(text) => Role::parse(&text).ok_or_else(|| input::invalid_field("role"))?,
    };
    Ok(Draft {
        username,
        display_name,
        role,
        password,
    })
}

fn salt(random: Random) -> Outcome<[u8; 16]> {
    let mut salt = [0u8; 16];
    random(&mut salt).map_err(|e| {
        log::error!("no random bytes: {e}");
        Failure::new(500, "Internal error")
    })?;
    Ok(salt)
}

fn create(access: &mut Access, body: &[u8], now: u64, random: Random) -> Response {
    // Phase 1, under the lock: the body, the name and the count (a refusal never pays the hash).
    let prepared = access.with(|home| -> Outcome<(Draft, [u8; 16])> {
        let draft = draft(&input::object(body)?)?;
        home.check_new_user(&draft.username)?;
        Ok((draft, salt(&mut *random)?))
    });
    let (draft, salt) = match prepared {
        Ok(prepared) => prepared,
        Err(e) => return failure(&e),
    };
    // Phase 2, with no lock: the hash.
    let password = PasswordHash::new(&draft.password, salt);
    // Phase 3, under the lock again: the name and the count are checked once more.
    access.with(|home| {
        let new = NewUser {
            username: draft.username,
            display_name: draft.display_name,
            role: draft.role,
            password,
        };
        match home.create_user(new, now, random) {
            Ok(user) => json(201, &user),
            Err(e) => failure(&e),
        }
    })
}

// ---- PUT /users/:id ----

/// The account of the request, none for Sowel's token.
fn caller_of(who: Option<&Identity>) -> Option<Id> {
    match who {
        Some(Identity::Account { id, .. }) => Some(*id),
        _ => None,
    }
}

fn update(home: &mut Home, caller: Option<Id>, id: &str, body: &[u8]) -> Response {
    // Sowel's order: the unknown id (404) beats the body (400).
    if let Err(e) = home.find_user(id) {
        return failure(&e);
    }
    let patch = (|| -> Outcome<UserPatch> {
        let fields = input::object(body)?;
        let display_name = match input::string(&fields, "displayName")? {
            Some(name) if !display_name_ok(&name) => {
                return Err(input::invalid_field("displayName"));
            }
            other => other,
        };
        let role = match input::string(&fields, "role")? {
            None => None,
            Some(text) => Some(Role::parse(&text).ok_or_else(|| input::invalid_field("role"))?),
        };
        Ok(UserPatch {
            display_name,
            role,
            enabled: input::boolean(&fields, "enabled")?,
        })
    })();
    match patch.and_then(|patch| home.update_user(caller, id, patch)) {
        Ok(user) => json(200, &user),
        Err(e) => failure(&e),
    }
}

// ---- PUT /me/password ----

/// What the two hashes need, taken under the lock.
struct PasswordJob {
    id: Id,
    current: String,
    new: String,
    /// The hash the current password is checked against.
    stored: PasswordHash,
    salt: [u8; 16],
}

fn change_password(
    access: &mut Access,
    who: Option<&Identity>,
    body: &[u8],
    now: u64,
    random: Random,
) -> Response {
    // Phase 1, under the lock: the body, the attempt counted, the hash to check against.
    let prepared = access.with(|home| -> Outcome<Option<PasswordJob>> {
        let Some(id) = caller_account(home, who) else {
            return Err(Failure::new(401, "Not authenticated"));
        };
        let fields = input::object(body)?;
        let current = required_string(&fields, "currentPassword")?;
        if current.is_empty() {
            return Err(input::invalid_field("currentPassword"));
        }
        let new = required_string(&fields, "newPassword")?;
        if !password_ok(&new) {
            return Err(input::invalid_field("newPassword"));
        }
        // No password of this size was ever accepted: no need to hash it (nor to count it).
        if current.len() > MAX_PASSWORD_BYTES {
            return Ok(None);
        }
        let stored = home.begin_password_change(&id, now)?;
        Ok(Some(PasswordJob {
            id,
            current,
            new,
            stored,
            salt: salt(&mut *random)?,
        }))
    });
    let PasswordJob {
        id,
        current,
        new,
        stored,
        salt,
    } = match prepared {
        Ok(Some(job)) => job,
        Ok(None) => return incorrect_password(),
        Err(e) => return failure(&e),
    };
    // Phase 2, with no lock: the current password, then the new hash (two hashes).
    let computed = pbkdf2_sha256(current.as_bytes(), &stored.salt, stored.iterations);
    if !ct_eq(&computed, &stored.hash) {
        return incorrect_password();
    }
    let new = PasswordHash::new(&new, salt);
    // Phase 3, under the lock again.
    access.with(
        |home| match home.finish_password_change(&id, &stored, new, now, random) {
            Ok(tokens) => {
                let mut answer = serde_json::to_value(&tokens).unwrap_or(Value::Null);
                if let Some(fields) = answer.as_object_mut() {
                    fields.insert("success".into(), json!(true));
                }
                json(200, &answer)
            }
            Err(e) => failure(&e),
        },
    )
}

fn incorrect_password() -> Response {
    error(401, "Current password is incorrect")
}
