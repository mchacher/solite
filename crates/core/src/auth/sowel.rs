//! The link with Sowel (spec 064, D91): a pairing code the admin asks for, and the one token Sowel
//! gets in exchange. The token is 32 random bytes written `swl_<64 hex>` (Sowel's own API tokens
//! are `swl_<64 hex>` too, `src/auth/auth-service.ts`); the box keeps its SHA-256 only, in
//! `sowel.json`. A token of 256 random bits needs no slow hash: the work of a guess is the bits,
//! not the hash, and the check runs on every request Sowel makes. The code lives in RAM only: one
//! at a time, a new one replaces the old one.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{ct_eq, hex, unhex};
use crate::devices::{Id, iso};
use crate::home::CLOCK_SET_AFTER_MS;

/// The first characters of the token Sowel holds.
pub const TOKEN_PREFIX: &str = "swl_";
/// Digits of a pairing code.
pub const CODE_DIGITS: usize = 6;
/// How long a pairing code is valid, in milliseconds: 5 minutes.
pub const CODE_TTL_MS: u64 = 300_000;
/// The most characters of the name and of the address Sowel gives at the pairing.
pub const MAX_LINK_NAME_CHARS: usize = 64;
pub const MAX_LINK_URL_CHARS: usize = 128;

/// SHA-256 of a token as the API writes it.
pub fn hash_token(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

/// A token as the API writes it, from 32 random bytes.
pub fn token_text(bytes: &[u8; 32]) -> String {
    format!("{TOKEN_PREFIX}{}", hex(bytes))
}

/// True for a name or an address of 1 to `max` characters without a control character.
pub fn link_text_ok(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.chars().count()) && !text.chars().any(char::is_control)
}

/// The Sowel the box is attached to: its token's hash, what Sowel called itself and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SowelLink {
    pub token_hash: [u8; 32],
    pub name: String,
    pub url: Option<String>,
    /// Milliseconds since 1970.
    pub attached_at: u64,
    /// The account the link was made under: a link whose account is not the home's is dropped
    /// (a reset made elsewhere, or by an older build, must not hand the new owner's box over).
    pub account_id: Id,
}

impl SowelLink {
    /// True when `token` is the one this link was made for (constant time on the hash).
    pub fn matches(&self, token: &str) -> bool {
        token.starts_with(TOKEN_PREFIX) && ct_eq(&hash_token(token), &self.token_hash)
    }
}

/// The pairing code asked for, with its date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingCode {
    code: String,
    issued_at: u64,
}

impl PairingCode {
    /// A code from 4 random bytes (the bias of `% 1 000 000` is under one in a thousand).
    pub fn new(random: [u8; 4], issued_at: u64) -> Self {
        let number = u32::from_le_bytes(random) % 1_000_000;
        PairingCode {
            code: format!("{number:0width$}", width = CODE_DIGITS),
            issued_at,
        }
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn expires_at(&self) -> u64 {
        self.issued_at.saturating_add(CODE_TTL_MS)
    }

    /// True while the code is valid at `now`: asked by `now` and not past its end.
    pub fn live(&self, now: u64) -> bool {
        self.issued_at <= now && now <= self.expires_at()
    }

    /// True when `text` is the code (constant time).
    pub fn matches(&self, text: &str) -> bool {
        ct_eq(self.code.as_bytes(), text.as_bytes())
    }

    /// A code asked before the clock was set (still in 1970) moves with its jump (D45).
    pub fn shift_before_clock(&mut self, jump: u64) {
        if self.issued_at < CLOCK_SET_AFTER_MS {
            self.issued_at = self.issued_at.saturating_add(jump);
        }
    }
}

/// The version of `sowel.json`'s layout.
const FILE_VERSION: u32 = 1;

/// `sowel.json`: the link with Sowel, in a file of its own so that `auth.json` keeps the shape
/// older builds read (a rollback leaves the box working, detached). `{"version":1}` for none.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FileDoc {
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "iso_opt")]
    attached_at: Option<u64>,
}

mod iso_opt {
    use super::iso;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(ms: &Option<u64>, s: S) -> Result<S::Ok, S::Error> {
        match ms {
            Some(ms) => iso::serialize(ms, s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
        iso::deserialize(d).map(Some)
    }
}

/// The link of `sowel.json`'s text, `None` for `{"version":1}`. Anything else that is not a whole,
/// valid link is an error (the caller reads it as "not attached": never a failure to start).
pub fn parse_link_file(text: &str) -> Result<Option<SowelLink>, String> {
    let doc: FileDoc = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if doc.version != FILE_VERSION {
        return Err(format!("unsupported version {}", doc.version));
    }
    let any = doc.token_hash.is_some()
        || doc.name.is_some()
        || doc.url.is_some()
        || doc.attached_at.is_some()
        || doc.account_id.is_some();
    let (Some(hash), Some(name), Some(attached_at), Some(account_id)) =
        (doc.token_hash, doc.name, doc.attached_at, doc.account_id)
    else {
        return if any {
            Err("a link that is not whole".into())
        } else {
            Ok(None)
        };
    };
    if !link_text_ok(&name, MAX_LINK_NAME_CHARS)
        || doc
            .url
            .as_deref()
            .is_some_and(|url| !link_text_ok(url, MAX_LINK_URL_CHARS))
    {
        return Err("invalid name or url".into());
    }
    Ok(Some(SowelLink {
        token_hash: unhex::<32>(&hash).ok_or("invalid token hash")?,
        name,
        url: doc.url,
        attached_at,
        account_id,
    }))
}

/// The text of `sowel.json` for a link, or `{"version":1}` for none.
pub fn link_file_json(link: Option<&SowelLink>) -> String {
    let doc = FileDoc {
        version: FILE_VERSION,
        token_hash: link.map(|l| hex(&l.token_hash)),
        account_id: link.map(|l| l.account_id),
        name: link.map(|l| l.name.clone()),
        url: link.and_then(|l| l.url.clone()),
        attached_at: link.map(|l| l.attached_at),
    };
    serde_json::to_string(&doc).unwrap_or_default()
}
