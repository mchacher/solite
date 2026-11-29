//! The home's side of the account (spec 029): the account, the sessions and the attempts it keeps,
//! the presence that confirms a person at the box, `auth.json`'s change flag for the saver, and the
//! factory reset. The password hash itself is computed by the API, outside the lock.

use std::fmt;
use std::sync::Arc;

use super::{CLOCK_SET_AFTER_MS, Home, ListCursor};
use crate::auth::{
    ACCESS_TTL_S, Account, AuthTokens, MAX_LINK_NAME_CHARS, MAX_LINK_URL_CHARS, NeverConfirmed,
    PairingCode, Presence, SowelLink, hash_token, link_file_json, link_text_ok, to_file_json,
    token_hex, token_text,
};
use crate::backup::{BackupState, BackupTicket};
use crate::devices::Id;
use crate::devices::Random;
use crate::failure::{Failure, Outcome};
use crate::live::{EngineEvent, Topic};
use crate::settings::Settings;
use crate::zones::ZoneUpdate;

/// The presence adapter the home holds: one, `NeverConfirmed` until the caller gives its own.
pub(super) struct PresenceSlot(Box<dyn Presence>);

impl Default for PresenceSlot {
    fn default() -> Self {
        PresenceSlot(Box::new(NeverConfirmed))
    }
}

impl fmt::Debug for PresenceSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PresenceSlot")
    }
}

/// Two tokens of 16 random bytes each.
fn draw_tokens(random: Random) -> Outcome<([u8; 16], [u8; 16])> {
    let mut access = [0u8; 16];
    let mut refresh = [0u8; 16];
    let drawn = random(&mut access).and_then(|()| random(&mut refresh));
    drawn.map_err(|e| {
        log::error!("no random bytes: {e}");
        Failure::new(500, "Internal error")
    })?;
    Ok((access, refresh))
}

impl Home {
    // ---- The account ----

    /// The account, if the setup was made.
    pub fn account(&self) -> Option<&Account> {
        self.account.as_ref()
    }

    /// True when there is no account: the API asks for the setup.
    pub fn setup_required(&self) -> bool {
        self.account.is_none()
    }

    /// The account read from `auth.json` (`None`: no account).
    pub fn load_auth(&mut self, account: Option<Account>) {
        self.account = account;
    }

    /// The text of `auth.json`: the account and its hash, or `{"version":1}`.
    pub fn auth_json(&self) -> String {
        to_file_json(self.account.as_ref())
    }

    /// True when the account changed since `auth.json` was last taken.
    pub fn auth_changed(&self) -> bool {
        self.auth_changed
    }

    /// `auth.json` as a cursor of one chunk if the account changed, and the flag cleared.
    pub fn take_auth_cursor(&mut self) -> Option<ListCursor> {
        if !self.auth_changed {
            return None;
        }
        self.auth_changed = false;
        Some(ListCursor::saved_auth())
    }

    pub fn mark_auth_changed(&mut self) {
        self.auth_changed = true;
    }

    /// The text of `sowel.json`: the link with Sowel, or `{"version":1}`.
    pub fn sowel_json(&self) -> String {
        link_file_json(self.sowel.as_ref())
    }

    /// True when the link changed since `sowel.json` was last taken.
    pub fn sowel_changed(&self) -> bool {
        self.sowel_changed
    }

    /// `sowel.json` as a cursor of one chunk if the link changed, and the flag cleared.
    pub fn take_sowel_cursor(&mut self) -> Option<ListCursor> {
        if !self.sowel_changed {
            return None;
        }
        self.sowel_changed = false;
        Some(ListCursor::saved_sowel())
    }

    pub fn mark_sowel_changed(&mut self) {
        self.sowel_changed = true;
    }

    /// The last login since the start, in milliseconds since 1970 (`lastLoginAt`).
    pub fn last_login_at(&self) -> Option<u64> {
        self.last_login
    }

    // ---- The presence ----

    /// Gives the home its presence adapter (the box's button, the Mac's always-yes).
    pub fn set_presence(&mut self, presence: impl Presence + 'static) {
        self.presence = PresenceSlot(Box::new(presence));
    }

    /// True while a person at the box has confirmed.
    pub fn presence_confirmed(&self) -> bool {
        self.presence.0.confirmed()
    }

    /// What the person must do to confirm.
    pub fn presence_hint(&self) -> &str {
        self.presence.0.hint()
    }

    // ---- The sessions ----

    /// True when `token` is the access token of a live session at `now`.
    pub fn access_valid(&self, token: &str, now: u64) -> bool {
        self.sessions.access_valid(token, now)
            || self.sowel.as_ref().is_some_and(|link| link.matches(token))
    }

    /// Notes a setup or login attempt that will hash; false when `MAX_ATTEMPTS` were made in the
    /// last minute (the caller answers 429, without hashing).
    pub fn allow_attempt(&mut self, now: u64) -> bool {
        self.attempts.allow(now)
    }

    /// Opens a session for the account and answers its tokens, with `lastLoginAt` set to `now`.
    fn open_session(
        &mut self,
        tokens: ([u8; 16], [u8; 16]),
        now: u64,
        logged_in: bool,
    ) -> Option<AuthTokens> {
        let account = self.account.as_ref()?;
        self.sessions.open(tokens.0, tokens.1, now);
        if logged_in {
            self.last_login = Some(now);
        }
        Some(AuthTokens {
            access_token: token_hex(&tokens.0),
            refresh_token: token_hex(&tokens.1),
            expires_in: ACCESS_TTL_S,
            user: account.user(self.last_login),
        })
    }

    /// The end of the setup: the account is made (403 `Setup already completed` when one exists,
    /// which is how two setups at once end), a session opened, `auth.json` marked to be written.
    /// The tokens are drawn first: a random source that fails makes nothing (500).
    pub fn set_up(&mut self, account: Account, now: u64, random: Random) -> Outcome<AuthTokens> {
        if self.account.is_some() {
            return Err(Failure::new(403, "Setup already completed"));
        }
        let tokens = draw_tokens(random)?;
        self.account = Some(account);
        self.auth_changed = true;
        self.open_session(tokens, now, true)
            .ok_or_else(|| Failure::new(500, "Internal error"))
    }

    /// A login whose password was checked: a session opened. 401 `Invalid credentials` when there
    /// is no account (the account was reset meanwhile).
    pub fn log_in(&mut self, now: u64, random: Random) -> Outcome<AuthTokens> {
        if self.account.is_none() {
            return Err(Failure::new(401, "Invalid credentials"));
        }
        let tokens = draw_tokens(random)?;
        self.open_session(tokens, now, true)
            .ok_or_else(|| Failure::new(500, "Internal error"))
    }

    /// `POST /auth/refresh`: a live refresh token closes its session and opens a new one
    /// (rotation); anything else is 401 `Invalid refresh token`.
    pub fn refresh_session(
        &mut self,
        refresh_token: &str,
        now: u64,
        random: Random,
    ) -> Outcome<AuthTokens> {
        let invalid = || Failure::new(401, "Invalid refresh token");
        if self.account.is_none() {
            return Err(invalid());
        }
        let tokens = draw_tokens(random)?;
        if !self.sessions.take_refresh(refresh_token, now) {
            return Err(invalid());
        }
        self.open_session(tokens, now, false).ok_or_else(invalid)
    }

    /// `POST /auth/logout`: closes the session of this refresh token (its access token with it).
    pub fn close_session(&mut self, refresh_token: &str) {
        self.sessions.close(refresh_token);
    }

    /// The dates the account keeps, taken before the clock was set, move by its jump (D45); the
    /// account's `createdAt` changes, so `auth.json` is written again.
    pub(super) fn shift_auth_before_clock(&mut self, jump: u64) {
        self.sessions.shift_before_clock(jump);
        self.attempts.shift_before_clock(jump);
        self.code_attempts.shift_before_clock(jump);
        if let Some(code) = self.pairing_code.as_mut() {
            code.shift_before_clock(jump);
        }
        if let Some(link) = self.sowel.as_mut()
            && link.attached_at < CLOCK_SET_AFTER_MS
        {
            link.attached_at = link.attached_at.saturating_add(jump);
            self.sowel_changed = true;
        }
        if let Some(at) = self.last_login.as_mut()
            && *at < CLOCK_SET_AFTER_MS
        {
            *at = at.saturating_add(jump);
        }
        if let Some(account) = self.account.as_mut()
            && account.created_at < CLOCK_SET_AFTER_MS
        {
            account.created_at = account.created_at.saturating_add(jump);
            self.auth_changed = true;
        }
    }

    // ---- The link with Sowel (spec 064, D91) ----

    /// The link read from `sowel.json` (`None`: not attached). Without an account there is none.
    /// A link made under another account than the home's is dropped, `sowel.json` is emptied and
    /// the line is logged (D91): a reset made by a build that does not know the link, then a new
    /// setup, must not leave the old Sowel's token valid.
    pub fn load_sowel_link(&mut self, link: Option<SowelLink>) {
        let Some(link) = link else {
            return;
        };
        let account = self.account.as_ref().map(|a| a.id);
        if account == Some(link.account_id) {
            self.sowel = Some(link);
        } else {
            log::warn!("sowel: the link belongs to another account, dropped");
            self.sowel_changed = true;
        }
    }

    /// True when `token` is the token of the Sowel the box is attached to.
    pub fn is_sowel_token(&self, token: &str) -> bool {
        self.sowel.as_ref().is_some_and(|link| link.matches(token))
    }

    /// The Sowel the box is attached to.
    pub fn sowel_link(&self) -> Option<&SowelLink> {
        self.sowel.as_ref()
    }

    /// When the pairing code asked for ends, if one is live at `now`.
    pub fn pairing_code_expires_at(&self, now: u64) -> Option<u64> {
        self.pairing_code
            .as_ref()
            .filter(|code| code.live(now))
            .map(PairingCode::expires_at)
    }

    /// `POST /system/sowel/pairing-code`: a new code replaces the one asked for before. 409 while
    /// attached (detach first). The code is drawn before anything changes.
    pub fn new_pairing_code(&mut self, now: u64, random: Random) -> Outcome<&PairingCode> {
        if self.sowel.is_some() {
            return Err(Failure::new(409, "Already attached to Sowel"));
        }
        let mut bytes = [0u8; 4];
        random(&mut bytes).map_err(|e| {
            log::error!("no random bytes: {e}");
            Failure::new(500, "Internal error")
        })?;
        Ok(&*self.pairing_code.insert(PairingCode::new(bytes, now)))
    }

    /// Notes an attempt at the pairing code; false when `MAX_ATTEMPTS` were made in the last
    /// minute (429). Apart from the login's attempts: a guess never locks the admin out.
    pub fn allow_code_attempt(&mut self, now: u64) -> bool {
        self.code_attempts.allow(now)
    }

    /// `POST /system/sowel/pair`: the code is right and live, Sowel gets its token (the only time
    /// the box says it) and the box is attached; `auth.json` is marked to be written. 401
    /// `Invalid pairing code` for a wrong, an ended or no code (the same text: no hint), 409 while
    /// attached. The code is spent by its first right use.
    pub fn pair_sowel(
        &mut self,
        code: &str,
        name: &str,
        url: Option<&str>,
        now: u64,
        random: Random,
    ) -> Outcome<String> {
        let Some(account_id) = self.account.as_ref().map(|a| a.id) else {
            return Err(Failure::new(403, "Setup required"));
        };
        if self.sowel.is_some() {
            return Err(Failure::new(409, "Already attached to Sowel"));
        }
        if !link_text_ok(name, MAX_LINK_NAME_CHARS)
            || url.is_some_and(|url| !link_text_ok(url, MAX_LINK_URL_CHARS))
        {
            return Err(Failure::new(400, "Invalid name or url"));
        }
        let right = self
            .pairing_code
            .as_ref()
            .is_some_and(|asked| asked.live(now) && asked.matches(code));
        if !right {
            return Err(Failure::new(401, "Invalid pairing code"));
        }
        let mut bytes = [0u8; 32];
        random(&mut bytes).map_err(|e| {
            log::error!("no random bytes: {e}");
            Failure::new(500, "Internal error")
        })?;
        let token = token_text(&bytes);
        self.pairing_code = None;
        self.sowel = Some(SowelLink {
            token_hash: hash_token(&token),
            name: name.to_string(),
            url: url.map(str::to_string),
            attached_at: now,
            account_id,
        });
        self.sowel_changed = true;
        self.live.emit(Topic::System, || EngineEvent::SowelChanged {
            attached: true,
        });
        Ok(token)
    }

    /// The token is gone: the pages hear of it, then every live connection opened with it is
    /// closed (the host's and the box's loops read the request at their next turn, within a
    /// second), so the revocation is at once for the stream as for the requests.
    fn revoked_sowel(&mut self) {
        self.live.emit(Topic::System, || EngineEvent::SowelChanged {
            attached: false,
        });
        self.live.close_via_sowel();
    }

    /// `DELETE /system/sowel`: the token is revoked, the box is its own again. True when it was
    /// attached. A code asked for and not used goes too.
    pub fn detach_sowel(&mut self) -> bool {
        self.pairing_code = None;
        let was = self.sowel.take().is_some();
        if was {
            self.sowel_changed = true;
            self.revoked_sowel();
        }
        was
    }

    // ---- The factory reset ----

    /// True while the pairing window is open, or devices that joined are still being set up
    /// after it closed (or an opening was asked and not taken yet).
    pub fn pairing_in_progress(&self) -> bool {
        let window = self.pairing();
        window.phase() != super::Phase::Closed || window.state(window.now()).0
    }

    /// The factory reset (R7), the core function the button's long press calls: 409 `Pairing in
    /// progress` while pairing runs; else every recipe instance, equipment, device (forgotten,
    /// they stay in the Zigbee network) and zone but the root is deleted as the API's deletions
    /// do (with their live events), the root's name and description are a first start's, the
    /// settings are emptied, the account and every session are gone. Every file is written by the
    /// saver. The Zigbee network (`zigbee.json`) and the Wi-Fi settings stay.
    pub fn factory_reset(&mut self, now: u64) -> Outcome<()> {
        if self.pairing_in_progress() {
            return Err(Failure::new(409, "Pairing in progress"));
        }
        if let Some(message) = self.releases.recipe_job_message() {
            return Err(Failure::new(409, message));
        }
        let recipes: Vec<Id> = self.recipes().instances().map(|i| i.id).collect();
        for id in recipes {
            if let Err(e) = self.delete_recipe_instance(&id.to_string()) {
                log::warn!("factory reset: recipe instance {id}: {}", e.message);
            }
        }
        // The installed script recipes go too: the runtimes are dropped here, their files are
        // removed by the saver (spec 042 R3.9).
        #[cfg(feature = "script-recipes")]
        self.drop_installed_scripts(now);
        let equipments: Vec<Id> = self
            .equipments()
            .list()
            .iter()
            .map(|e| e.equipment.id)
            .collect();
        for id in equipments {
            if let Err(e) = self.delete_equipment(&id.to_string(), now) {
                log::warn!("factory reset: equipment {id}: {}", e.message);
            }
        }
        let devices: Vec<Id> = self.devices.list().iter().map(|d| d.device.id).collect();
        for id in devices {
            self.remove_device(&id.to_string(), now);
        }
        // Leaves first: a zone with children is refused. At most `MAX_ZONES` passes.
        loop {
            let leaf = self
                .zones()
                .list()
                .iter()
                .find(|z| {
                    z.id != Id::ROOT_ZONE
                        && !self
                            .zones()
                            .list()
                            .iter()
                            .any(|o| o.parent_id == Some(z.id))
                })
                .map(|z| z.id);
            let Some(leaf) = leaf else {
                break;
            };
            if let Err(e) = self.delete_zone(&leaf.to_string(), now) {
                log::warn!("factory reset: zone {leaf}: {}", e.message);
                break;
            }
        }
        let first_start = self.zones().get(&Id::ROOT_ZONE).is_some_and(|root| {
            root.name == "Maison"
                && root.icon.as_deref() == Some("home")
                && root.description.is_none()
        });
        if !first_start {
            let reset = ZoneUpdate {
                name: Some("Maison".into()),
                icon: Some(Some("home".into())),
                description: Some(None),
                ..Default::default()
            };
            if let Err(e) = self.update_zone(&Id::ROOT_ZONE.to_string(), reset, now) {
                log::warn!("factory reset: root zone: {}", e.message);
            }
        }
        self.delete_all_modes();
        self.remove_widgets_file();
        let keys: Vec<String> = self.settings.to_map().keys().cloned().collect();
        if !keys.is_empty() {
            self.settings = Settings::default();
            self.settings_changed = true;
            self.forget_sunlight();
            self.live
                .emit(Topic::System, || EngineEvent::SettingsChanged { keys });
        }
        self.account = None;
        // `sowel.json` is written empty by the saver (the token is gone with the account).
        if self.sowel.take().is_some() {
            self.sowel_changed = true;
            self.revoked_sowel();
        }
        self.pairing_code = None;
        self.code_attempts.clear();
        self.sessions.clear();
        self.attempts.clear();
        self.last_login = None;
        self.auth_changed = true;
        self.recompute(now);
        Ok(())
    }

    // ---- Backup (spec 035) ----

    /// The backup state, shared with the saver (it writes no file while an export reads them).
    pub fn backup_state(&self) -> Arc<BackupState> {
        Arc::clone(&self.backup)
    }

    /// Starts a backup job: 409 `A restore waits for the restart` or `Backup already in
    /// progress`. The ticket ends the job when it is dropped.
    pub fn backup_begin(&self, restore: bool) -> Outcome<BackupTicket> {
        // A recipe job and a backup do not run together (spec 042 R3.1).
        if self.releases.recipe_job_message().is_some() {
            return Err(Failure::new(409, "Backup already in progress"));
        }
        self.backup.begin(restore)
    }
}
