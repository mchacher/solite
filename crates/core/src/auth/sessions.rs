//! The sessions (R2) and the attempts (R3.6), both in RAM only and both bounded.

use std::cell::Cell;

use super::{
    ACCESS_TTL_S, ATTEMPT_WINDOW_MS, CLOCK_ORDER_MS, MAX_ATTEMPTS, MAX_SESSIONS, REFRESH_GRACE_MS,
    REFRESH_TTL_S, Role, ct_eq, hex, unhex,
};
use crate::devices::Id;
use crate::home::CLOCK_SET_AFTER_MS;

/// True when `at` is after `now` by more than two requests' times can be out of order: the clock
/// went back. A time read before the clock was set (still in 1970) says nothing of a date taken or
/// moved since.
fn after_clock(at: u64, now: u64) -> bool {
    let set_since = now < CLOCK_SET_AFTER_MS && at >= CLOCK_SET_AFTER_MS;
    !set_since && at > now.saturating_add(CLOCK_ORDER_MS)
}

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
    /// The refresh token this session's pair replaced, while neither token of the pair was used:
    /// presented again within `REFRESH_GRACE_MS` of the renewal (the answer was lost), it gets
    /// the same pair. One per session, so at most `MAX_SESSIONS`; 17 bytes in each. A `Cell`, as
    /// the check of an access token reads the sessions only.
    previous: Cell<Option<[u8; 16]>>,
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

/// The pair a previous refresh token gets again, and whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replay {
    pub access: [u8; 16],
    pub refresh: [u8; 16],
    pub account: Id,
    pub role: Role,
    /// Seconds left to the access token.
    pub expires_in: u64,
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

/// The index of the session whose previous refresh token is `wanted`, in the same way.
fn find_previous(items: &[Session], wanted: &[u8; 16]) -> Option<usize> {
    let mut found = None;
    for (index, session) in items.iter().enumerate() {
        let previous = session.previous.get();
        if ct_eq(&previous.unwrap_or_default(), wanted) && previous.is_some() {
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
            previous: Cell::new(None),
            account,
            role,
            opened_at: now,
        });
    }

    /// As `open_as`, for the pair that replaces the refresh token `previous`, which keeps
    /// answering this pair for `REFRESH_GRACE_MS` while the pair is not used.
    pub fn open_renewed(
        &mut self,
        access: [u8; 16],
        refresh: [u8; 16],
        previous: &str,
        account: Id,
        role: Role,
        now: u64,
    ) {
        self.open_as(access, refresh, account, role, now);
        if let Some(session) = self.items.last() {
            session.previous.set(unhex::<16>(previous));
        }
    }

    /// The pair that replaced this refresh token less than `REFRESH_GRACE_MS` ago and was not
    /// used since: what a client whose answer was lost gets again. Changes nothing.
    pub fn replay(&self, token: &str, now: u64) -> Option<Replay> {
        let bytes = unhex::<16>(token)?;
        let session = &self.items[find_previous(&self.items, &bytes)?];
        if after_clock(session.opened_at, now) {
            return None;
        }
        let age = now.saturating_sub(session.opened_at);
        (age <= REFRESH_GRACE_MS).then(|| Replay {
            access: session.access,
            refresh: session.refresh,
            account: session.account,
            role: session.role,
            expires_in: ACCESS_TTL_S.saturating_sub(age / 1000),
        })
    }

    /// True when `token` is the access token of a live session: not opened after `now` (see
    /// `CLOCK_ORDER_MS`) and not past its end (the last millisecond of the lifetime is still valid).
    pub fn access_valid(&self, token: &str, now: u64) -> bool {
        self.who(token, now).is_some()
    }

    /// The account and role of the live session whose access token this is.
    pub fn who(&self, token: &str, now: u64) -> Option<(Id, Role)> {
        let bytes = unhex::<16>(token)?;
        find(&self.items, &bytes, |s| &s.access)
            .map(|i| &self.items[i])
            .filter(|s| !after_clock(s.opened_at, now) && now <= s.access_until())
            .map(|s| {
                // The client has the new pair: the token it replaced is worth nothing anymore.
                s.previous.set(None);
                (s.account, s.role)
            })
    }

    /// Closes the session of this refresh token and says whether it was live (not opened
    /// after `now`, not past its end): the caller then opens the next one (rotation). A token that is past its
    /// end is closed too.
    pub fn take_refresh(&mut self, token: &str, now: u64) -> bool {
        self.take_refresh_of(token, now).is_some()
    }

    /// As `take_refresh`, and the account and role of the session closed when it was live.
    pub fn take_refresh_of(&mut self, token: &str, now: u64) -> Option<(Id, Role)> {
        let bytes = unhex::<16>(token)?;
        let index = find(&self.items, &bytes, |s| &s.refresh)?;
        let session = self.items.remove(index);
        (!after_clock(session.opened_at, now) && now <= session.refresh_until())
            .then_some((session.account, session.role))
    }

    /// Closes every session of an account (its role or `enabled` changed, it was deleted, its
    /// password changed: Sowel's revocation).
    pub fn close_account(&mut self, account: &Id) {
        self.items.retain(|s| s.account != *account);
    }

    /// Closes the session of this refresh token, if any: the current one, or the one it replaced
    /// (a logout from a client whose renewal answer was lost).
    pub fn close(&mut self, token: &str) {
        let Some(bytes) = unhex::<16>(token) else {
            return;
        };
        let index = find(&self.items, &bytes, |s| &s.refresh)
            .or_else(|| find_previous(&self.items, &bytes));
        if let Some(index) = index {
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

    /// A session opened more than `CLOCK_ORDER_MS` after `now` (the clock went back) is expired:
    /// dropped.
    pub fn drop_after(&mut self, now: u64) {
        self.items.retain(|s| !after_clock(s.opened_at, now));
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
    /// `MAX_ATTEMPTS` were made less than `ATTEMPT_WINDOW_MS` ago. An attempt dated more than
    /// `CLOCK_ORDER_MS` after `now` (the clock went back) is dropped, so it never blocks.
    pub fn allow(&mut self, now: u64) -> bool {
        self.times
            .retain(|&t| !after_clock(t, now) && now.saturating_sub(t) < ATTEMPT_WINDOW_MS);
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
        self.times.retain(|&t| !after_clock(t, now));
    }
}
