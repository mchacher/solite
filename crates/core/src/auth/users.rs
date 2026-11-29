//! `users.json` (spec 077, R1): the home's accounts besides the first, which stays in `auth.json`.
//! `{"version":1,"owner":<the first account's id>,"users":[...]}`, each entry Sowel's `User`
//! fields but `lastLoginAt` (kept in RAM, never written, D47) and a `password` record as
//! `auth.json`'s. The file is never held: the home reads it for a request and drops it (D105).

use serde::{Deserialize, Serialize};

use super::file::FilePassword;
use super::{Language, PasswordHash, Preferences, Role, User, display_name_ok, username_ok};
use crate::devices::{Id, iso};

/// Accounts in all: the first one (in `auth.json`) and up to seven in `users.json` (D105). Their
/// sessions are the 8 of `MAX_SESSIONS`, shared.
pub const MAX_ACCOUNTS: usize = 8;
/// The most bytes of `users.json`: it is read whole for a request and dropped with it, never held.
pub const MAX_USERS_FILE_BYTES: usize = 4 * 1024;

/// The version of the file's layout.
const VERSION: u32 = 1;

/// An account besides the first: Sowel's `User` but `lastLoginAt`, and its password hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalUser {
    pub id: Id,
    pub username: String,
    pub display_name: String,
    pub role: Role,
    pub language: Language,
    pub enabled: bool,
    pub created_at: u64,
    pub password: PasswordHash,
}

impl LocalUser {
    /// The account as Sowel's `User`; `last_login_at` is the last login since the start.
    pub fn user(&self, last_login_at: Option<u64>) -> User {
        User {
            id: self.id,
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            role: self.role,
            preferences: Preferences {
                language: self.language,
            },
            enabled: self.enabled,
            last_login_at,
            created_at: self.created_at,
        }
    }
}

/// What `users.json` holds: the accounts and the first account they were made under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsersFile {
    pub owner: Id,
    pub users: Vec<LocalUser>,
}

// The layout of `users.json` ignores the fields it does not know (a later release adds some, and
// a rollback keeps its accounts); a write drops them. `auth.json`'s parser stays strict.
#[derive(Serialize, Deserialize)]
struct Doc {
    version: u32,
    owner: Id,
    users: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: Id,
    username: String,
    display_name: String,
    role: String,
    preferences: FilePreferences,
    enabled: bool,
    #[serde(with = "iso")]
    created_at: u64,
    password: FilePassword,
}

#[derive(Serialize, Deserialize)]
struct FilePreferences {
    language: String,
}

/// The accounts of a file's text. An error for a text past `MAX_USERS_FILE_BYTES`, one that is not
/// this file's layout, a version other than 1, more than `MAX_ACCOUNTS - 1` entries, a name, a
/// role or a language outside the rules, a user name or an id used twice, or a password record
/// outside `auth.json`'s rules.
pub fn parse_users_file(text: &str) -> Result<UsersFile, String> {
    if text.len() > MAX_USERS_FILE_BYTES {
        return Err(format!("{} bytes, over {MAX_USERS_FILE_BYTES}", text.len()));
    }
    let doc: Doc = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if doc.version != VERSION {
        return Err(format!("unsupported version {}", doc.version));
    }
    if doc.users.len() >= MAX_ACCOUNTS {
        return Err(format!("{} users", doc.users.len()));
    }
    let mut users: Vec<LocalUser> = Vec::with_capacity(doc.users.len());
    for entry in doc.users {
        if !username_ok(&entry.username) {
            return Err("invalid username".into());
        }
        if !display_name_ok(&entry.display_name) {
            return Err("invalid displayName".into());
        }
        let role = Role::parse(&entry.role).ok_or("invalid role")?;
        let language = Language::parse(&entry.preferences.language).ok_or("invalid language")?;
        let password = entry.password.parse()?;
        if users
            .iter()
            .any(|u| u.id == entry.id || u.username == entry.username)
        {
            return Err("a user name or an id used twice".into());
        }
        users.push(LocalUser {
            id: entry.id,
            username: entry.username,
            display_name: entry.display_name,
            role,
            language,
            enabled: entry.enabled,
            created_at: entry.created_at,
            password,
        });
    }
    Ok(UsersFile {
        owner: doc.owner,
        users,
    })
}

/// The file's text in pieces to write one after the other: the header, then one piece for each
/// account, then the end. Their lengths added are the file's size.
pub fn users_parts(owner: Id, users: &[LocalUser]) -> Vec<String> {
    let mut parts = Vec::with_capacity(users.len() + 2);
    parts.push(format!(
        "{{\"version\":{VERSION},\"owner\":\"{owner}\",\"users\":["
    ));
    for (index, user) in users.iter().enumerate() {
        let entry = Entry {
            id: user.id,
            username: user.username.clone(),
            display_name: user.display_name.clone(),
            role: user.role.as_str().to_string(),
            preferences: FilePreferences {
                language: user.language.as_str().to_string(),
            },
            enabled: user.enabled,
            created_at: user.created_at,
            password: FilePassword::of(&user.password),
        };
        // Plain strings and numbers: serialising cannot fail. If it did, the piece is empty and
        // the file is not one the loader accepts: it is never read as other accounts.
        let mut text = serde_json::to_string(&entry).unwrap_or_default();
        if index > 0 {
            text.insert(0, ',');
        }
        parts.push(text);
    }
    parts.push("]}".to_string());
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Id {
        Id::from_random([n; 16])
    }

    fn user(n: u8, name: &str) -> LocalUser {
        LocalUser {
            id: id(n),
            username: name.into(),
            display_name: format!("Name {n}"),
            role: Role::Standard,
            language: Language::En,
            enabled: true,
            created_at: 1_795_252_323_120,
            password: PasswordHash {
                iterations: 1_000,
                salt: [n; 16],
                hash: [n + 1; 32],
            },
        }
    }

    fn text(owner: Id, users: &[LocalUser]) -> String {
        users_parts(owner, users).concat()
    }

    #[test]
    fn the_file_round_trips_and_keeps_the_order() {
        let mut second = user(2, "lea");
        second.role = Role::Admin;
        second.enabled = false;
        let users = vec![user(1, "paul"), second];
        let parsed = parse_users_file(&text(id(9), &users)).unwrap();
        assert_eq!(parsed.owner, id(9));
        assert_eq!(parsed.users, users);
        let empty = parse_users_file(&text(id(9), &[])).unwrap();
        assert!(empty.users.is_empty());
    }

    #[test]
    fn the_written_file_has_sowels_user_fields_and_no_last_login() {
        let written = text(id(9), &[user(1, "paul")]);
        let value: serde_json::Value = serde_json::from_str(&written).unwrap();
        let entry = &value["users"][0];
        for field in [
            "id",
            "username",
            "displayName",
            "role",
            "preferences",
            "enabled",
            "createdAt",
            "password",
        ] {
            assert!(entry.get(field).is_some(), "{field}");
        }
        assert!(entry.get("lastLoginAt").is_none());
        assert_eq!(value["owner"], id(9).to_string());
        assert_eq!(entry["preferences"]["language"], "en");
    }

    #[test]
    fn the_owner_is_read_back_so_the_caller_can_compare_it() {
        let parsed = parse_users_file(&text(id(1), &[user(2, "a")])).unwrap();
        assert_ne!(parsed.owner, id(2));
        assert_eq!(parsed.owner, id(1));
    }

    #[test]
    fn a_file_past_4_kib_does_not_parse() {
        let mut long = text(id(9), &[user(1, "paul")]);
        long.push_str(&" ".repeat(MAX_USERS_FILE_BYTES));
        assert!(parse_users_file(&long).is_err());
    }

    #[test]
    fn a_corrupt_or_out_of_rule_file_does_not_parse() {
        let good = text(id(9), &[user(1, "paul")]);
        assert!(parse_users_file("{").is_err());
        assert!(parse_users_file("").is_err());
        assert!(parse_users_file(&good.replace("\"version\":1", "\"version\":2")).is_err());
        assert!(parse_users_file(&good.replace("\"standard\"", "\"root\"")).is_err());
        assert!(parse_users_file(&good.replace("\"en\"", "\"de\"")).is_err());
        assert!(parse_users_file(&good.replace("\"paul\"", "\"\"")).is_err());
        assert!(parse_users_file(&good.replace("pbkdf2-sha256", "md5")).is_err());
        // An unknown field of an entry is ignored (a later release adds some).
        assert!(parse_users_file(&good.replace("}}]}", "},\"extra\":1}]}")).is_ok());
        let twice = text(id(9), &[user(1, "paul"), user(2, "paul")]);
        assert!(parse_users_file(&twice).is_err());
        let eight: Vec<LocalUser> = (1..=8).map(|n| user(n, &format!("u{n}"))).collect();
        assert!(parse_users_file(&text(id(9), &eight)).is_err());
    }
}
