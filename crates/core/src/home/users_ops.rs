//! The accounts on the home (spec 077): Sowel's `src/api/routes/users.ts` and `me.ts`, and the
//! lookup of a login. The first account is in RAM (`auth.json`, written by the saver); the others
//! live in `users.json` and are never held between requests (the worst case has no room, D105):
//! each method reads the file through the storage the impacts use (`read_capped`, size first),
//! works and drops what it read, as `dashboard_ops.rs` does. A write goes through the request's own
//! call, not the saver, and is refused while a backup reads the files.

use super::{Home, new_id};
use crate::auth::{
    ACCESS_TTL_S, AuthTokens, Language, LocalUser, MAX_ACCOUNTS, MAX_USERS_FILE_BYTES,
    PasswordHash, Role, User, UsersFile, ct_eq, parse_users_file, token_hex, users_parts,
};
use crate::devices::{Id, Random};
use crate::engine::USERS_FILE;
use crate::failure::{Failure, Outcome};

/// What `users.json` is for a request.
enum Read {
    /// The accounts besides the first (none for a missing file, one of another first account, or
    /// no storage).
    Users(Vec<LocalUser>),
    /// A file that cannot be read, parsed or is past its cap: no other account logs in, every
    /// write is refused, the file is never overwritten.
    Unreadable,
}

/// An account for a login: what the password is checked against, and the state it was in.
#[derive(Debug, Clone)]
pub struct LoginTarget {
    pub id: Id,
    pub role: Role,
    pub enabled: bool,
    pub hash: PasswordHash,
}

/// A new account whose password is already hashed (the hash runs outside the home's lock).
#[derive(Debug)]
pub struct NewUser {
    pub username: String,
    pub display_name: String,
    pub role: Role,
    pub password: PasswordHash,
}

/// What `PUT /users/:id` may change, each field already checked for its bounds.
#[derive(Debug, Default)]
pub struct UserPatch {
    pub display_name: Option<String>,
    pub role: Option<Role>,
    pub enabled: Option<bool>,
}

fn user_not_found() -> Failure {
    Failure::new(404, "User not found")
}

fn first_account() -> Failure {
    Failure::new(400, "Cannot change the first account")
}

fn own_account_disable() -> Failure {
    Failure::new(400, "Cannot disable your own account")
}

fn unreadable_file() -> Failure {
    Failure::new(500, "Users file unreadable")
}

impl Home {
    // ---- The file ----

    fn warn_users(&self, reason: &str) {
        if !self.users_warned.replace(true) {
            log::warn!("users: no other account, {USERS_FILE} is not usable: {reason}");
        }
    }

    /// The accounts besides the first, read for one request.
    fn read_users(&self) -> Read {
        let (Some(storage), Some(owner)) = (
            self.impact_storage(),
            self.account.as_ref().map(|account| account.id),
        ) else {
            return Read::Users(Vec::new());
        };
        // Twice the cap: a file between the cap and that is read to be refused; one past it is
        // not read at all. Either way it is unreadable, its writes are refused and it is never
        // overwritten (only the factory reset removes it).
        const READ_CAP: usize = 2 * MAX_USERS_FILE_BYTES;
        match storage.read_capped(USERS_FILE, READ_CAP) {
            Err(reason) => {
                self.warn_users(&reason);
                Read::Unreadable
            }
            Ok(None) => match storage.over_cap(USERS_FILE, READ_CAP) {
                Ok(false) => Read::Users(Vec::new()),
                Ok(true) => {
                    self.warn_users("the file is too large");
                    Read::Unreadable
                }
                Err(reason) => {
                    self.warn_users(&reason);
                    Read::Unreadable
                }
            },
            Ok(Some(text)) => match parse_users_file(&text) {
                Err(reason) => {
                    self.warn_users(&reason);
                    Read::Unreadable
                }
                Ok(UsersFile {
                    owner: found,
                    users,
                }) => Read::Users(if found == owner { users } else { Vec::new() }),
            },
        }
    }

    /// The accounts for a write: 500 `Users file unreadable` rather than overwrite a file that is
    /// not understood.
    fn users_for_write(&self) -> Outcome<Vec<LocalUser>> {
        match self.read_users() {
            Read::Users(users) => Ok(users),
            Read::Unreadable => Err(unreadable_file()),
        }
    }

    /// Writes the file from `users`. `full` is the 409's message when it would pass the cap. A
    /// backup that reads the files, or a restore that waits for the restart, refuses it (409); a
    /// failure is 500 and the file is as it was (the storage replaces a file whole or not at all).
    fn write_users(&self, users: &[LocalUser], full: &str) -> Outcome<()> {
        let (Some(storage), Some(owner)) = (
            self.impact_storage(),
            self.account.as_ref().map(|account| account.id),
        ) else {
            return Err(Failure::new(500, "The users are not kept here"));
        };
        let parts = users_parts(owner, users);
        if parts.iter().map(String::len).sum::<usize>() > MAX_USERS_FILE_BYTES {
            return Err(Failure::new(409, full));
        }
        let state = self.backup_state();
        if state.is_pending() {
            return Err(Failure::new(409, "A restore waits for the restart"));
        }
        let Some(_writing) = state.try_write() else {
            return Err(Failure::new(409, "A backup is running, try again"));
        };
        let mut parts = parts.into_iter();
        storage
            .write(USERS_FILE, &mut || Ok(parts.next()))
            .map_err(|reason| {
                log::error!("users: {reason}");
                Failure::new(500, "Cannot save the users")
            })?;
        self.users_warned.set(false);
        Ok(())
    }

    /// The factory reset: the file is deleted. A failure (a backup is reading the files) is
    /// logged: the accounts left belong to a first account that is gone, and the load drops them
    /// (their `owner` is not the next first account's).
    pub(super) fn remove_users_file(&self) {
        let Some(storage) = self.impact_storage() else {
            return;
        };
        let state = self.backup_state();
        let Some(_writing) = state.try_write().filter(|_| !state.is_pending()) else {
            log::warn!("users: file not deleted, a backup or a restore is on");
            return;
        };
        if let Err(reason) = storage.remove(USERS_FILE) {
            log::warn!("users: file not deleted: {reason}");
        }
        self.users_warned.set(false);
    }

    /// The factory reset: `device-values.json` is deleted too, so the readings of the devices
    /// forgotten are not applied to a device paired again with the same id (spec 082). A failure
    /// is logged: the load skips the entries whose device is not found.
    pub(super) fn remove_device_values_file(&self) {
        let Some(storage) = self.impact_storage() else {
            return;
        };
        let state = self.backup_state();
        let Some(_writing) = state.try_write().filter(|_| !state.is_pending()) else {
            log::warn!("device-values: file not deleted, a backup or a restore is on");
            return;
        };
        if let Err(reason) = storage.remove(crate::engine::DEVICE_VALUES_FILE) {
            log::warn!("device-values: file not deleted: {reason}");
        }
    }

    // ---- Last logins ----

    /// The last login of an account since the start, in milliseconds since 1970.
    pub(super) fn last_login_of(&self, id: &Id) -> Option<u64> {
        self.last_logins
            .iter()
            .find(|(who, _)| who == id)
            .map(|(_, at)| *at)
    }

    /// Notes a login: one entry for each account, at most `MAX_ACCOUNTS` (an account deleted
    /// drops its own).
    pub(super) fn note_login(&mut self, id: Id, now: u64) {
        if let Some(entry) = self.last_logins.iter_mut().find(|(who, _)| *who == id) {
            entry.1 = now;
            return;
        }
        if self.last_logins.len() >= MAX_ACCOUNTS {
            self.last_logins.remove(0);
        }
        self.last_logins.push((id, now));
    }

    // ---- Who is who ----

    /// The accounts as Sowel's `User` list: the first one first, then the others in the order they
    /// were made. A file that cannot be used gives the first alone.
    pub fn list_users(&self) -> Vec<User> {
        let Some(first) = self.account.as_ref() else {
            return Vec::new();
        };
        let mut list = vec![first.user(self.last_login_of(&first.id))];
        if let Read::Users(mut users) = self.read_users() {
            crate::sort::sort_by_key(&mut users, |u| u.created_at);
            list.extend(users.iter().map(|u| u.user(self.last_login_of(&u.id))));
        }
        list
    }

    /// The account of this id as Sowel's `User`.
    pub fn user_by_id(&self, id: &Id) -> Option<User> {
        let first = self.account.as_ref()?;
        if first.id == *id {
            return Some(first.user(self.last_login_of(id)));
        }
        match self.read_users() {
            Read::Users(users) => users
                .iter()
                .find(|u| u.id == *id)
                .map(|u| u.user(self.last_login_of(id))),
            Read::Unreadable => None,
        }
    }

    /// 404 `User not found` or the account of a request's id; 500 `Users file unreadable` when the
    /// file of the other accounts is not understood.
    pub fn find_user(&self, id: &str) -> Outcome<User> {
        let id = Id::parse(id).ok_or_else(user_not_found)?;
        if self.account.as_ref().is_some_and(|first| first.id != id) {
            // A file that is not understood is 500 for every write of `/users`, even before 404.
            self.users_for_write()?;
        }
        self.user_by_id(&id).ok_or_else(user_not_found)
    }

    /// The account a login names: the first account, else the file's. `None` for a name nobody
    /// has, and for a file that cannot be used (the first account still logs in).
    pub fn login_target(&self, username: &str) -> Option<LoginTarget> {
        let first = self.account.as_ref()?;
        if ct_eq(first.username.as_bytes(), username.as_bytes()) {
            return Some(LoginTarget {
                id: first.id,
                role: Role::Admin,
                enabled: true,
                hash: first.password.clone(),
            });
        }
        let Read::Users(users) = self.read_users() else {
            return None;
        };
        let mut found = None;
        // Every entry is compared, so the time does not tell where the name is.
        for user in users {
            if ct_eq(user.username.as_bytes(), username.as_bytes()) {
                found = Some(LoginTarget {
                    id: user.id,
                    role: user.role,
                    enabled: user.enabled,
                    hash: user.password,
                });
            }
        }
        found
    }

    /// The first account's id, if the setup was made.
    pub fn first_account_id(&self) -> Option<Id> {
        self.account.as_ref().map(|account| account.id)
    }

    // ---- /users ----

    /// The checks of a create that need no hash: 500 for a file not understood, 409 `Username
    /// already exists`, 409 `Too many users`. Run first, so a refusal never pays the hash.
    pub fn check_new_user(&self, username: &str) -> Outcome<()> {
        let users = self.users_for_write()?;
        self.check_room(&users, username)
    }

    fn check_room(&self, users: &[LocalUser], username: &str) -> Outcome<()> {
        let taken = self
            .account
            .as_ref()
            .is_some_and(|first| first.username == username)
            || users.iter().any(|u| u.username == username);
        if taken {
            return Err(Failure::new(409, "Username already exists"));
        }
        if users.len() + 1 >= MAX_ACCOUNTS {
            return Err(Failure::new(409, "Too many users"));
        }
        Ok(())
    }

    /// `POST /users`: the same checks again (two creates at once: the second answers 409), then
    /// the file written. 409 `Too many users` also when the file would pass its cap.
    pub fn create_user(&mut self, new: NewUser, now: u64, random: Random) -> Outcome<User> {
        let mut users = self.users_for_write()?;
        self.check_room(&users, &new.username)?;
        let id = new_id(random)?;
        users.push(LocalUser {
            id,
            username: new.username,
            display_name: new.display_name,
            role: new.role,
            language: Language::Fr,
            enabled: true,
            created_at: now,
            password: new.password,
        });
        self.write_users(&users, "Too many users")?;
        Ok(users[users.len() - 1].user(None))
    }

    /// `PUT /users/:id` (and `PUT /me`, which changes the display name only). 404 for an unknown
    /// id; 400 `Cannot disable your own account` (`caller` is the account of the request) when
    /// `enabled` is false for the caller; 400 `Cannot change the first account` when its role or
    /// `enabled` would really change; 400 `Cannot remove the last admin` (Sowel's rule: never met
    /// while the first account is an administrator). A role or `enabled` that changes ends the
    /// account's sessions.
    pub fn update_user(&mut self, caller: Option<Id>, id: &str, patch: UserPatch) -> Outcome<User> {
        let id = Id::parse(id).ok_or_else(user_not_found)?;
        let Some(first) = self.account.as_ref() else {
            return Err(user_not_found());
        };
        let disables_self = caller == Some(id) && patch.enabled == Some(false);
        if first.id == id {
            if disables_self {
                return Err(own_account_disable());
            }
            if patch.role.is_some_and(|role| role != Role::Admin) || patch.enabled == Some(false) {
                return Err(first_account());
            }
            if let Some(name) = patch.display_name
                && let Some(account) = self.account.as_mut()
                && account.display_name != name
            {
                account.display_name = name;
                self.auth_changed = true;
            }
            return self.user_by_id(&id).ok_or_else(user_not_found);
        }
        let mut users = self.users_for_write()?;
        let at = users
            .iter()
            .position(|u| u.id == id)
            .ok_or_else(user_not_found)?;
        if disables_self {
            return Err(own_account_disable());
        }
        let existing = users[at].clone();
        let next_role = patch.role.unwrap_or(existing.role);
        let next_enabled = patch.enabled.unwrap_or(existing.enabled);
        // The first account is an enabled administrator: with it counted, the last-admin rule
        // can only be met if it changes.
        let enabled_admins = 1 + users
            .iter()
            .filter(|u| u.role == Role::Admin && u.enabled)
            .count();
        if existing.role == Role::Admin
            && existing.enabled
            && !(next_role == Role::Admin && next_enabled)
            && enabled_admins <= 1
        {
            return Err(Failure::new(
                400,
                if next_role == Role::Admin {
                    "Cannot disable the last admin"
                } else {
                    "Cannot remove the last admin"
                },
            ));
        }
        let entry = &mut users[at];
        if let Some(name) = patch.display_name {
            entry.display_name = name;
        }
        entry.role = next_role;
        entry.enabled = next_enabled;
        let updated = entry.user(self.last_login_of(&id));
        if *entry != existing {
            self.write_users(&users, "Users file is full")?;
        }
        if next_role != existing.role || next_enabled != existing.enabled {
            self.close_account_sessions(&id);
        }
        Ok(updated)
    }

    /// `DELETE /users/:id`: 404, then 400 `Cannot delete your own account` (`caller` is the
    /// account of the request), then 400 `Cannot change the first account`. The account's
    /// sessions end with it.
    pub fn delete_user(&mut self, caller: Option<Id>, id: &str) -> Outcome<()> {
        let id = Id::parse(id).ok_or_else(user_not_found)?;
        let Some(first) = self.account.as_ref().map(|account| account.id) else {
            return Err(user_not_found());
        };
        if first == id {
            return Err(if caller == Some(id) {
                Failure::new(400, "Cannot delete your own account")
            } else {
                first_account()
            });
        }
        let mut users = self.users_for_write()?;
        let at = users
            .iter()
            .position(|u| u.id == id)
            .ok_or_else(user_not_found)?;
        if caller == Some(id) {
            return Err(Failure::new(400, "Cannot delete your own account"));
        }
        users.remove(at);
        self.write_users(&users, "Users file is full")?;
        self.close_account_sessions(&id);
        self.last_logins.retain(|(who, _)| *who != id);
        Ok(())
    }

    // ---- /me ----

    /// `PUT /me/preferences`: the language of the account.
    pub fn set_language(&mut self, id: &Id, language: Language) -> Outcome<User> {
        let Some(first) = self.account.as_mut() else {
            return Err(user_not_found());
        };
        if first.id == *id {
            if first.language != language {
                first.language = language;
                self.auth_changed = true;
            }
            return self.user_by_id(id).ok_or_else(user_not_found);
        }
        let mut users = self.users_for_write()?;
        let entry = users
            .iter_mut()
            .find(|u| u.id == *id)
            .ok_or_else(user_not_found)?;
        if entry.language != language {
            entry.language = language;
            self.write_users(&users, "Users file is full")?;
        }
        self.user_by_id(id).ok_or_else(user_not_found)
    }

    // ---- The password ----

    /// The first part of `PUT /me/password`, under the lock: the attempt is counted (429), the
    /// hash the current password is checked against is taken (404 for an account that is gone,
    /// 500 for a file not understood).
    pub fn begin_password_change(&mut self, id: &Id, now: u64) -> Outcome<PasswordHash> {
        if !self.attempts.allow(now) {
            return Err(Failure::new(429, "Rate limit exceeded, retry in 1 minute"));
        }
        self.password_of(id)
    }

    pub(super) fn password_of(&self, id: &Id) -> Outcome<PasswordHash> {
        let first = self.account.as_ref().ok_or_else(user_not_found)?;
        if first.id == *id {
            return Ok(first.password.clone());
        }
        self.users_for_write()?
            .into_iter()
            .find(|u| u.id == *id)
            .map(|u| u.password)
            .ok_or_else(user_not_found)
    }

    /// The last part of `PUT /me/password`, under the lock again: the account is looked at again
    /// (the hash checked is still its own, else 401 `Current password is incorrect`), the new
    /// hash written, every session of the account ended, a new one opened and answered. The
    /// tokens are drawn first; a failed write changes nothing.
    pub fn finish_password_change(
        &mut self,
        id: &Id,
        checked: &PasswordHash,
        new: PasswordHash,
        now: u64,
        random: Random,
    ) -> Outcome<AuthTokens> {
        let tokens = super::auth_ops::draw_tokens(random)?;
        // Sowel's reissueSession refuses a disabled or gone account ("User not found or
        // disabled"): here the gate's own 401, as for an account whose sessions are closed.
        if !self.user_by_id(id).is_some_and(|user| user.enabled) {
            return Err(Failure::new(401, "Invalid or expired token"));
        }
        if self.password_of(id)? != *checked {
            return Err(Failure::new(401, "Current password is incorrect"));
        }
        let role = if self.account.as_ref().is_some_and(|first| first.id == *id) {
            if let Some(account) = self.account.as_mut() {
                account.password = new;
            }
            self.auth_changed = true;
            Role::Admin
        } else {
            let mut users = self.users_for_write()?;
            let entry = users
                .iter_mut()
                .find(|u| u.id == *id)
                .ok_or_else(user_not_found)?;
            entry.password = new;
            let role = entry.role;
            self.write_users(&users, "Users file is full")?;
            role
        };
        self.close_account_sessions(id);
        self.sessions.open_as(tokens.0, tokens.1, *id, role, now);
        let user = self.user_by_id(id).ok_or_else(user_not_found)?;
        Ok(AuthTokens {
            access_token: token_hex(&tokens.0),
            refresh_token: token_hex(&tokens.1),
            expires_in: ACCESS_TTL_S,
            user,
        })
    }
}
