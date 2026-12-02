//! The sessions (R2) and the attempts (R3.6), both in RAM only and both bounded.

use super::{
    ACCESS_TTL_S, ATTEMPT_WINDOW_MS, MAX_ATTEMPTS, MAX_SESSIONS, REFRESH_TTL_S, Role, ct_eq, hex,
    unhex,
};
use crate::devices::Id;
use crate::home::CLOCK_SET_AFTER_MS;

/// A token as the API writes it: 32 lowercase hexadecimal characters.
pub fn token_hex(bytes: &[u8; 16]) -> String {
    hex(bytes)
}

/// Who a request is: an account (its id and role), or the Sowel the box is attached to (D91), a
/// standard session plus its own detach (D125, `users::standard_refusal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Identity {
    Sowel,
    Account { id: Id, role: Role },
}

/// One login: an access token and a refresh token, each 16 random bytes, and the account it
/// belongs to (spec 077): its id and role, 17 bytes more in each of the 8 sessions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    access: [u8; 16],
    refresh: [u8; 16],
    account: Id,
    role: Role,
    /// Milliseconds since 1970, on the wall clock the home is given.
    opened_at: u64,
}

impl Session {
    /// The end of the access token: its lifetime after the opening (not stored: 16 bytes less in
    /// each of the 8 sessions).
    fn access_until(&self) -> u64 {
        self.opened_at.saturating_add(ACCESS_TTL_S * 1000)
    }

    /// The end of the refresh token, likewise.
    fn refresh_until(&self) -> u64 {
        self.opened_at.saturating_add(REFRESH_TTL_S * 1000)
    }
}

/// The open sessions, oldest first: at most `MAX_SESSIONS`.
#[derive(Debug, Default)]
pub struct Sessions {
    items: Vec<Session>,
}

/// The index of the session whose `token` (by `pick`) is `wanted`, looking at all of them in the
/// same time whatever the answer.
fn find(items: &[Session], wanted: &[u8; 16], pick: fn(&Session) -> &[u8; 16]) -> Option<usize> {
    let mut found = None;
    for (index, session) in items.iter().enumerate() {
        if ct_eq(pick(session), wanted) {
            found = Some(index);
        }
    }
    found
}

impl Sessions {
    pub fn new() -> Self {
        Sessions::default()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Opens a session of no account, an administrator's, at `now` (what the sessions were before
    /// spec 077; no account's revocation reaches it): the home opens with `open_as`.
    pub fn open(&mut self, access: [u8; 16], refresh: [u8; 16], now: u64) {
        self.open_as(access, refresh, Id::NIL, Role::Admin, now);
    }

    /// Opens a session of an account at `now`; the ninth drops the one opened first, whoever's it
    /// is.
    pub fn open_as(
        &mut self,
        access: [u8; 16],
        refresh: [u8; 16],
        account: Id,
        role: Role,
        now: u64,
    ) {
        if self.items.len() >= MAX_SESSIONS {
            self.items.remove(0);
        }
        self.items.push(Session {
            access,
            refresh,
            account,
            role,
            opened_at: now,
        });
    }

    /// True when `token` is the access token of a live session: opened by `now` and not past its
    /// end (the last millisecond of the lifetime is still valid).
    pub fn access_valid(&self, token: &str, now: u64) -> bool {
        self.who(token, now).is_some()
    }

    /// The account and role of the live session whose access token this is.
    pub fn who(&self, token: &str, now: u64) -> Option<(Id, Role)> {
        let bytes = unhex::<16>(token)?;
        find(&self.items, &bytes, |s| &s.access)
            .map(|i| &self.items[i])
            .filter(|s| s.opened_at <= now && now <= s.access_until())
            .map(|s| (s.account, s.role))
    }

    /// Closes the session of this refresh token and says whether it was live (opened by `now`,
    /// not past its end): the caller then opens the next one (rotation). A token that is past its
    /// end is closed too.
    pub fn take_refresh(&mut self, token: &str, now: u64) -> bool {
        self.take_refresh_of(token, now).is_some()
    }

    /// As `take_refresh`, and the account and role of the session closed when it was live.
    pub fn take_refresh_of(&mut self, token: &str, now: u64) -> Option<(Id, Role)> {
        let bytes = unhex::<16>(token)?;
        let index = find(&self.items, &bytes, |s| &s.refresh)?;
        let session = self.items.remove(index);
        (session.opened_at <= now && now <= session.refresh_until())
            .then_some((session.account, session.role))
    }

    /// Closes every session of an account (its role or `enabled` changed, it was deleted, its
    /// password changed: Sowel's revocation).
    pub fn close_account(&mut self, account: &Id) {
        self.items.retain(|s| s.account != *account);
    }

    /// Closes the session of this refresh token, if any.
    pub fn close(&mut self, token: &str) {
        let Some(bytes) = unhex::<16>(token) else {
            return;
        };
        if let Some(index) = find(&self.items, &bytes, |s| &s.refresh) {
            self.items.remove(index);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// The dates taken before the clock was set (still in 1970) move forward by the clock's jump
    /// (D45), as the devices' do.
    pub fn shift_before_clock(&mut self, jump: u64) {
        for session in &mut self.items {
            if session.opened_at < CLOCK_SET_AFTER_MS {
                session.opened_at = session.opened_at.saturating_add(jump);
            }
        }
    }

    /// A session opened after `now` (the clock went back) is expired: dropped.
    pub fn drop_after(&mut self, now: u64) {
        self.items.retain(|s| s.opened_at <= now);
    }

    /// The sessions whose refresh token ended are dropped (what no token can use anymore).
    pub fn drop_ended(&mut self, now: u64) {
        self.items.retain(|s| now <= s.refresh_until());
    }
}

/// The times of the last attempts that hashed, to refuse the eleventh within a minute: at most
/// `MAX_ATTEMPTS` kept.
#[derive(Debug, Default)]
pub struct Attempts {
    times: Vec<u64>,
}

impl Attempts {
    pub fn new() -> Self {
        Attempts::default()
    }

    pub fn len(&self) -> usize {
        self.times.len()
    }

    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    /// Notes an attempt at `now` and says whether it is accepted: false (and nothing noted) when
    /// `MAX_ATTEMPTS` were made less than `ATTEMPT_WINDOW_MS` ago. An attempt dated after `now`
    /// (the clock went back) is dropped, so it never blocks.
    pub fn allow(&mut self, now: u64) -> bool {
        self.times
            .retain(|&t| t <= now && now - t < ATTEMPT_WINDOW_MS);
        if self.times.len() >= MAX_ATTEMPTS {
            return false;
        }
        // Room for exactly the bound, not the doubling's 16 (80 bytes, not 128).
        if self.times.capacity() == 0 {
            self.times.reserve_exact(MAX_ATTEMPTS);
        }
        self.times.push(now);
        true
    }

    pub fn clear(&mut self) {
        self.times.clear();
    }

    pub fn shift_before_clock(&mut self, jump: u64) {
        for time in &mut self.times {
            if *time < CLOCK_SET_AFTER_MS {
                *time = time.saturating_add(jump);
            }
        }
    }

    pub fn drop_after(&mut self, now: u64) {
        self.times.retain(|&t| t <= now);
    }
}
