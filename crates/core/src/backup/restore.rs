//! The restore (R5, R6): the body read once through a 4 KB buffer into staged copies, everything
//! checked as it is read; only when the whole file holds is the marker written. The staged copies
//! replace the live files at the next start (`apply_pending`), before the home is loaded.

use std::io::{ErrorKind, Read};

use hmac::Mac;
use serde_json::json;
use sha2::{Digest, Sha256};

use super::check::{check, is_checked};
use super::crypto::{HmacSha256, Keys, apply, derive_master, hmac};
use super::export::log_derivation;
use super::format::{
    FLAG_ENCRYPTED, FORMAT, HEADER_BYTES, Header, KIND_END, KIND_FILE, MAC_BYTES, MAGIC, Manifest,
    ManifestFile, PREFIX_BYTES,
};
use super::{
    ARCHIVE_FILES, BackupFiles, BackupTicket, CHUNK_BYTES, EXTRA_REMOVALS, HOME_FILES, LINK_FILE,
    MAX_ACCOUNT_BYTES, MAX_ARCHIVE_BYTES, MAX_BACKUP_ITERATIONS, MAX_FILE_BYTES, MAX_FILES,
    MAX_LINK_BYTES, MAX_MANIFEST_BYTES, MAX_NAME_BYTES, MAX_SCRIPT_FILES, Pacing, Refusal,
    StagedFile, WIFI_FILE, ZIGBEE_FILE, archive_entry, archive_file, is_script_name,
    password_from_header, password_required,
};
use crate::api::Response;
use crate::auth::{MIN_ITERATIONS, ct_eq, hex};
use crate::engine::{AUTH_FILE, USERS_FILE};
use crate::radio::backup as radio_backup;

/// The last line of the marker: a marker without it was cut short and is not trusted.
const MARKER_END: &str = "end";

fn truncated() -> Refusal {
    Refusal::invalid("truncated")
}

fn too_large() -> Refusal {
    Refusal::new(413, "Backup too large")
}

/// A failure of the adapter: 500, logged.
fn failed(message: impl std::fmt::Display) -> Refusal {
    log::warn!("backup: restore failed: {message}");
    Refusal::new(500, format!("Restore failed: {message}"))
}

/// The body, counted against `MAX_ARCHIVE_BYTES`, and authenticated as it is read.
struct Wire<'a> {
    source: &'a mut dyn Read,
    mac: Option<HmacSha256>,
    count: usize,
}

impl Wire<'_> {
    /// Reads up to `buf.len()` bytes, until the body ends; the count read.
    fn read_up_to(&mut self, buf: &mut [u8]) -> Result<usize, Refusal> {
        let mut filled = 0;
        while filled < buf.len() {
            match self.source.read(&mut buf[filled..]) {
                Ok(0) => break,
                Ok(count) => filled += count,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                // A client that went away: the body ends there.
                Err(_) => break,
            }
        }
        // The bytes actually read count, not the size asked for: an archive of exactly the bound is
        // accepted, even though the last probe asks for one byte past it.
        self.count += filled;
        if self.count > MAX_ARCHIVE_BYTES {
            return Err(too_large());
        }
        Ok(filled)
    }

    /// Reads exactly `buf.len()` bytes; a body that ends early is `truncated`. `authenticated`:
    /// the bytes are part of what the MAC covers.
    fn read_exact(&mut self, buf: &mut [u8], authenticated: bool) -> Result<(), Refusal> {
        if self.read_up_to(buf)? != buf.len() {
            return Err(truncated());
        }
        if authenticated && let Some(mac) = self.mac.as_mut() {
            mac.update(buf);
        }
        Ok(())
    }

    fn byte(&mut self) -> Result<u8, Refusal> {
        let mut one = [0u8; 1];
        self.read_exact(&mut one, true)?;
        Ok(one[0])
    }

    fn u16(&mut self) -> Result<u16, Refusal> {
        let mut two = [0u8; 2];
        self.read_exact(&mut two, true)?;
        Ok(u16::from_le_bytes(two))
    }
}

/// What the request asked besides the file: `?wifi=true` and `?accounts=true`.
#[derive(Clone, Copy)]
struct Asked {
    wifi: bool,
    accounts: bool,
}

/// What a restore did.
struct Done {
    lines: usize,
    wifi: bool,
    accounts: bool,
}

impl BackupTicket {
    /// Restores the archive of `source` (R5, R6): the declared length over `MAX_ARCHIVE_BYTES`
    /// is 413 before a byte is read, the password of the header `X-Backup-Password` missing is
    /// 400, then the body is read once, validated whole, staged, and committed. `wifi`: also
    /// restore the Wi-Fi settings and the network link setting (ignored when the adapter has
    /// none); `accounts`: also restore the accounts (spec 108). The answer is Sowel's
    /// `{"success": true, "message", "files", "wifi", "accounts"}` or `{"error"}`; after a refusal the body
    /// is not read to its end: the caller closes the connection. The ticket stays `pending` after
    /// a success until the restart.
    // The two flags are the query's two pairs, as the API gives them.
    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        mut self,
        wifi: bool,
        accounts: bool,
        content_length: Option<u64>,
        password_header: Option<&str>,
        source: &mut dyn Read,
        files: &mut dyn BackupFiles,
        pacing: &mut dyn Pacing,
    ) -> Response {
        if content_length.is_some_and(|length| length > MAX_ARCHIVE_BYTES as u64) {
            return too_large().response();
        }
        let Some(password) = password_from_header(password_header) else {
            return password_required().response();
        };
        let mut staging = false;
        match run(
            &mut self,
            &password,
            Asked { wifi, accounts },
            source,
            files,
            pacing,
            &mut staging,
        ) {
            Ok(done) => {
                let message = if files.restarts() {
                    "Backup restored: Solite restarts, log in again after it"
                } else {
                    "Backup restored: restart the host to load it"
                };
                Response {
                    status: 200,
                    body: Some(
                        json!({
                            "success": true,
                            "message": message,
                            "files": done.lines,
                            "wifi": done.wifi,
                            "accounts": done.accounts,
                        })
                        .to_string(),
                    ),
                }
            }
            Err(refusal) => {
                if staging && let Err(e) = files.discard() {
                    log::warn!("backup: cannot remove the staged copies: {e}");
                }
                refusal.response()
            }
        }
    }
}

/// A file name for a message: only if it is short printable ASCII.
fn shown(name: &[u8]) -> String {
    if !name.is_empty() && name.iter().all(u8::is_ascii_graphic) {
        String::from_utf8_lossy(name).into_owned()
    } else {
        "?".to_string()
    }
}

fn run(
    ticket: &mut BackupTicket,
    password: &str,
    asked: Asked,
    source: &mut dyn Read,
    files: &mut dyn BackupFiles,
    pacing: &mut dyn Pacing,
    staging: &mut bool,
) -> Result<Done, Refusal> {
    let mut wire = Wire {
        source,
        mac: None,
        count: 0,
    };
    // The magic and the format first: a newer file is refused before anything else is read.
    let mut header = [0u8; HEADER_BYTES];
    let got = wire.read_up_to(&mut header[..PREFIX_BYTES])?;
    let seen = got.min(MAGIC.len());
    if got == 0 || header[..seen] != MAGIC[..seen] {
        return Err(Refusal::invalid("not a Solite backup"));
    }
    if got < PREFIX_BYTES {
        return Err(truncated());
    }
    match u16::from_le_bytes([header[8], header[9]]) {
        FORMAT => {}
        newer if newer > FORMAT => {
            return Err(Refusal::new(
                400,
                "Backup made by a newer version of Solite",
            ));
        }
        other => return Err(Refusal::invalid(format!("unsupported format {other}"))),
    }
    wire.read_exact(&mut header[PREFIX_BYTES..], false)?;
    let parsed = Header::parse_rest(&header);
    if !(MIN_ITERATIONS..=MAX_BACKUP_ITERATIONS).contains(&parsed.iterations) {
        return Err(Refusal::invalid("iterations out of range"));
    }
    let derive_from = pacing.now_ms();
    let master = derive_master(
        password.as_bytes(),
        &parsed.salt,
        parsed.iterations,
        &mut || pacing.pause(),
    );
    log_derivation(
        pacing.now_ms().saturating_sub(derive_from),
        parsed.iterations,
    );
    let keys = Keys::new(&master);
    if !ct_eq(&keys.key_check(), &parsed.key_check) {
        return Err(Refusal::new(400, "Wrong backup password"));
    }
    let mut mac = hmac(&keys.authentication);
    mac.update(&header);
    wire.mac = Some(mac);

    files.discard().map_err(failed)?;
    *staging = true;
    let Asked { wifi, accounts } = asked;
    let keep_wifi = wifi && files.has_wifi();
    // The account's text, checked once whole.
    let mut account_text: Option<Vec<u8>> = None;
    // One buffer, on the heap: the chunk read, decrypted in place, written.
    let mut buffer = vec![0u8; CHUNK_BYTES];
    // At most `MAX_FILES`: each name once.
    let mut entries: Vec<ManifestFile> = Vec::new();
    let mut staged: Vec<String> = Vec::new();
    let mut scripts = 0usize;
    loop {
        match wire.byte()? {
            KIND_END => break,
            KIND_FILE => {}
            other => return Err(Refusal::invalid(format!("unknown entry kind {other}"))),
        }
        if entries.len() >= MAX_FILES {
            return Err(Refusal::invalid("too many files"));
        }
        let name_len = usize::from(wire.byte()?);
        let mut name = [0u8; MAX_NAME_BYTES];
        if name_len > name.len() {
            return Err(Refusal::invalid("unknown file"));
        }
        wire.read_exact(&mut name[..name_len], true)?;
        let flags = wire.byte()?;
        let Some(file) = std::str::from_utf8(&name[..name_len])
            .ok()
            .and_then(archive_entry)
        else {
            return Err(Refusal::invalid(format!(
                "unknown file {}",
                shown(&name[..name_len])
            )));
        };
        if entries.iter().any(|e| e.name == file.name) {
            return Err(Refusal::invalid(format!("{} twice", file.name)));
        }
        if is_script_name(&file.name) {
            scripts += 1;
            if scripts > MAX_SCRIPT_FILES {
                return Err(Refusal::invalid("too many script recipes"));
            }
        }
        if flags != if file.encrypted { FLAG_ENCRYPTED } else { 0 } {
            return Err(Refusal::invalid(format!("{} stored wrongly", file.name)));
        }
        // What a restore leaves alone unless asked: the Wi-Fi settings and the link setting
        // (`wifi`), the accounts (`accounts`).
        // The link setting is staged after the entry, once checked: never a reason to fail.
        let wanted = match file.name.as_str() {
            WIFI_FILE => keep_wifi,
            LINK_FILE => false,
            AUTH_FILE | USERS_FILE => accounts,
            _ => true,
        };
        let mut writer: Option<Box<dyn StagedFile>> = if wanted {
            Some(files.stage(&file.name).map_err(failed)?)
        } else {
            None
        };
        // The two files that are read as they pass, to be checked whole (at most their bound).
        let mut seen: Option<Vec<u8>> =
            matches!(file.name.as_str(), LINK_FILE | AUTH_FILE).then(Vec::new);
        // The link's own bound is a limit of what is kept, not of the archive: past it the entry
        // is read through and ignored, up to the generic bound.
        let max_bytes = if file.name == LINK_FILE {
            MAX_FILE_BYTES
        } else {
            file.max_bytes
        };
        let mut link_over = false;
        let index = u32::try_from(entries.len()).unwrap_or(u32::MAX);
        let mut cipher = file.encrypted.then(|| keys.cipher(&parsed.nonce, index));
        let mut hash = Sha256::new();
        let mut size = 0u64;
        loop {
            let len = usize::from(wire.u16()?);
            if len == 0 {
                break;
            }
            if len > CHUNK_BYTES {
                return Err(Refusal::invalid("chunk too long"));
            }
            if size + len as u64 > max_bytes as u64 {
                return Err(Refusal::invalid(format!("{} too large", file.name)));
            }
            wire.read_exact(&mut buffer[..len], true)?;
            // The hash and the MAC are of the ciphertext, as stored.
            hash.update(&buffer[..len]);
            size += len as u64;
            if let Some(cipher) = cipher.as_mut() {
                apply(cipher, &mut buffer[..len]);
            }
            if let Some(writer) = writer.as_mut() {
                writer.write_all(&buffer[..len]).map_err(failed)?;
            }
            if let Some(seen) = seen.as_mut() {
                if seen.len() + len > MAX_ACCOUNT_BYTES.max(MAX_LINK_BYTES) {
                    link_over = true;
                } else {
                    seen.extend_from_slice(&buffer[..len]);
                }
            }
        }
        match (file.name.as_str(), seen.take()) {
            (LINK_FILE, Some(text)) => {
                let valid = !link_over
                    && text.len() <= MAX_LINK_BYTES
                    && std::str::from_utf8(&text)
                        .is_ok_and(|text| crate::network::parse(Some(text)).1.is_none());
                if !valid {
                    log::warn!("backup: link.json is not a network setting, ignored");
                } else if keep_wifi {
                    let mut writer = files.stage(LINK_FILE).map_err(failed)?;
                    writer.write_all(&text).map_err(failed)?;
                    writer.finish().map_err(failed)?;
                    staged.push(LINK_FILE.to_string());
                }
            }
            (AUTH_FILE, Some(text)) => account_text = Some(text),
            _ => {}
        }
        if let Some(writer) = writer.take() {
            // Closed and synced: on the flash before the marker is written.
            writer.finish().map_err(failed)?;
            staged.push(file.name.clone());
        }
        entries.push(ManifestFile {
            name: file.name,
            size,
            sha256: hex(&hash.finalize()),
            encrypted: file.encrypted,
        });
    }

    let manifest_len = usize::from(wire.u16()?);
    if manifest_len == 0 || manifest_len > MAX_MANIFEST_BYTES {
        return Err(Refusal::invalid("manifest too long"));
    }
    let mut manifest = vec![0u8; manifest_len];
    wire.read_exact(&mut manifest, true)?;
    let expected = wire
        .mac
        .take()
        .map(|mac| mac.finalize().into_bytes())
        .ok_or_else(|| failed("no MAC"))?;
    let mut tag = [0u8; MAC_BYTES];
    wire.read_exact(&mut tag, false)?;
    if !ct_eq(&expected, &tag) {
        return Err(Refusal::invalid("the file is damaged or was changed"));
    }
    let manifest: Manifest =
        serde_json::from_slice(&manifest).map_err(|_| Refusal::invalid("unreadable manifest"))?;
    if manifest.version != FORMAT || manifest.files != entries {
        return Err(Refusal::invalid("the manifest does not match the files"));
    }
    // Nothing after the MAC.
    let mut more = [0u8; 1];
    if wire.read_up_to(&mut more)? != 0 {
        return Err(Refusal::invalid("data after the end"));
    }

    // The scripts the archive adds to the box's own stay within the engine's bound.
    if scripts > 0 {
        let kept = files
            .scripts()
            .map_err(failed)?
            .iter()
            .map(|id| crate::engine::script_file(id))
            .filter(|name| is_script_name(name) && !entries.iter().any(|e| &e.name == name))
            .count();
        if kept + scripts > MAX_SCRIPT_FILES {
            return Err(Refusal::new(400, "Too many script recipes (at most 8)"));
        }
    }

    // Accounts asked for: `auth.json` with an account (`users.json` is optional: a box with one
    // account has none). A box never goes back to its first setup through a restore.
    if accounts {
        let has = |name: &str| entries.iter().any(|e| e.name == name);
        let account = account_text
            .as_deref()
            .and_then(|text| std::str::from_utf8(text).ok())
            .is_some_and(|text| matches!(crate::auth::parse_file(text), Ok(Some(_))));
        if !(has(AUTH_FILE) && account) {
            return Err(Refusal::new(400, "Backup holds no account to restore"));
        }
    }

    // What the next start parses is read now, one file at a time: a home this version cannot
    // read is refused while the box's own is whole.
    for name in staged.iter().filter(|name| is_checked(name)) {
        let Some(copy) = files.open_staged(name).map_err(failed)? else {
            return Err(failed(format!("{name}: the staged copy is missing")));
        };
        if let Err(e) = check(name, copy) {
            if e.is_io() {
                return Err(failed(format!("{name}: {e}")));
            }
            log::warn!("backup: {name} of the archive cannot be read: {e}");
            return Err(Refusal::new(
                400,
                format!(
                    "This version of Solite cannot read {name} of the backup: it is damaged, or made by a newer Solite (update, then restore)"
                ),
            ));
        }
    }

    // Everything holds: the marker names what the next start does, in the order of the archive.
    let mut marker = String::new();
    // `files` counts the files restored: the removals of the home's own files are not counted.
    let lines = staged.len();
    for name in &staged {
        marker.push_str(&format!("promote {name}\n"));
    }
    // A home file the archive does not have is removed: the home is the archive's.
    for file in &ARCHIVE_FILES[..HOME_FILES] {
        if !entries.iter().any(|e| e.name == file.name) {
            marker.push_str(&format!("remove {}\n", file.name));
        }
    }
    // Accounts restored from an archive with no `users.json`: the box's other accounts go, the
    // archive's accounts replace the box's.
    if staged.iter().any(|n| n == AUTH_FILE) && !entries.iter().any(|e| e.name == USERS_FILE) {
        marker.push_str(&format!("remove {USERS_FILE}\n"));
    }
    for name in EXTRA_REMOVALS {
        marker.push_str(&format!("remove {name}\n"));
    }
    marker.push_str(MARKER_END);
    marker.push('\n');
    files.commit(&marker).map_err(failed)?;
    ticket.set_pending();
    Ok(Done {
        lines,
        wifi: staged.iter().any(|name| name == WIFI_FILE),
        accounts: staged.iter().any(|name| name == AUTH_FILE),
    })
}

/// One line of the marker.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Promote(String),
    Remove(&'static str),
}

/// The marker's steps, or `None` when it does not parse: a line that is not `promote <name>` with
/// a name of the archive (a fixed file or `scripts/<id>.srs`, at most `MAX_SCRIPT_FILES` of them)
/// or `remove <name>` with a home file or an extra removal, or no `end` line (a marker cut short).
fn parse_marker(text: &str) -> Option<Vec<Step>> {
    let mut steps = Vec::new();
    let mut scripts = 0usize;
    let mut lines = text.lines();
    loop {
        let line = lines.next()?;
        if line == MARKER_END {
            return lines.next().is_none().then_some(steps);
        }
        let (verb, name) = line.split_once(' ')?;
        steps.push(match verb {
            "promote" => {
                if is_script_name(name) {
                    scripts += 1;
                    if scripts > MAX_SCRIPT_FILES {
                        return None;
                    }
                    Step::Promote(name.to_string())
                } else {
                    Step::Promote(archive_file(name)?.name.to_string())
                }
            }
            "remove" => Step::Remove(
                match ARCHIVE_FILES[..HOME_FILES]
                    .iter()
                    .find(|file| file.name == name)
                {
                    Some(file) => file.name,
                    None if name == USERS_FILE => USERS_FILE,
                    None => EXTRA_REMOVALS
                        .iter()
                        .copied()
                        .find(|extra| *extra == name)?,
                },
            ),
            _ => return None,
        });
        // At most one step per file of the archive, and one per extra removal.
        if steps.len() > MAX_FILES + EXTRA_REMOVALS.len() {
            return None;
        }
    }
}

fn read_text(reader: Box<dyn Read>) -> Option<String> {
    let mut text = String::new();
    // Bounded: a file of the archive is at most `MAX_FILE_BYTES`.
    reader
        .take(MAX_FILE_BYTES as u64)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// Before `zigbee.json` is promoted: the live network, if it is another one, is kept under its
/// PAN id (the keys of the radio's current network are never lost), and the one-shot mark that
/// asks the network start to leave it is written (R7). Nothing when the staged copy is gone (an
/// interrupted application finished).
fn prepare_zigbee(files: &mut dyn BackupFiles) -> Result<(), String> {
    if files.open_staged(ZIGBEE_FILE)?.is_none() {
        return Ok(());
    }
    let live = files.open(ZIGBEE_FILE)?.and_then(read_text);
    let staged = files.open_staged(ZIGBEE_FILE)?.and_then(read_text);
    if let Some(live) = live {
        let same = match (radio_backup::parse(&live), staged.as_deref()) {
            (Some(a), Some(staged)) => radio_backup::parse(staged)
                .is_some_and(|b| a.pan_id == b.pan_id && a.extended_pan_id == b.extended_pan_id),
            _ => false,
        };
        if !same {
            files.set_aside(ZIGBEE_FILE, &radio_backup::pan_label(&live))?;
        }
    }
    files.set_restore_mark()
}

/// Applies a committed restore (R6), first thing at every start, before anything reads the data
/// folder: the staged copies replace the live files and the home files the archive lacked are
/// removed, then the marker goes. An interruption is finished by the next call: the marker still
/// names what is left. A staged copy without a marker (a refused or interrupted restore) is
/// removed; a marker that does not parse is discarded whole, with its copies. The number of files
/// restored (promoted; the removals are not counted).
pub fn apply_pending(files: &mut dyn BackupFiles) -> Result<usize, String> {
    let Some(text) = files.pending()? else {
        files.discard()?;
        return Ok(0);
    };
    let Some(steps) = parse_marker(&text) else {
        log::warn!("backup: the restore marker is not valid, the staged copies are removed");
        files.discard()?;
        return Ok(0);
    };
    for step in &steps {
        match step {
            Step::Promote(name) => {
                if name == ZIGBEE_FILE {
                    prepare_zigbee(files)?;
                }
                files.promote(name)?;
            }
            Step::Remove(name) => files.remove(name)?,
        }
    }
    files.clear_pending()?;
    let restored = steps
        .iter()
        .filter(|step| matches!(step, Step::Promote(_)))
        .count();
    log::info!("backup: {restored} files restored");
    Ok(restored)
}
