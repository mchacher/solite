//! The Sowel contract check (spec 027, R1; spec 120): Solite's names and values are Sowel's, or a
//! documented deviation, and its catalogue gives each category the type, unit and direction of
//! Sowel's `src/shared/category-table.ts`, and what each equipment type binds is what Sowel's
//! `src/shared/equipment-contracts.ts` says, or a listed difference (spec 127). Three inputs:
//!
//! - the snapshot `contract/sowel-snapshot.json`, extracted from the Sowel repository (its
//!   `src/shared/types.ts`, `src/core/timezone.ts`, its routes and its `home.*` keys) and checked
//!   in, so CI checks without Sowel;
//! - the Sowel repository itself when it is present (`SOWEL_REPO`, else `../sowel` beside this
//!   repository): Solite is then checked against it too, and a snapshot that differs is a warning;
//! - `docs/sowel-subset.md`: what Solite has (its tables must equal the code), what of Sowel it
//!   leaves out on purpose, the former names it still has, and the deviations, each with its reason.
//!
//! `SOWEL_SNAPSHOT=write cargo test -p solite-core --features script-recipes --test sowel_contract` rewrites the snapshot
//! from the Sowel repository.
//!
//! `SOWEL_STRICT=1` (the `Sowel contract` workflow, on Sowel's `main`): the repository must be there,
//! and a snapshot that differs from it is a failure.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use solite_core::api::{ROUTES, Reach, Request, Response, handle};
use solite_core::devices::catalog::{DataSpec, OrderSpec};
use solite_core::devices::{DeviceStatus, Devices, PowerSource, ValueType, catalog};
use solite_core::equipments::contracts::CONTRACTS;
use solite_core::equipments::{EquipmentFamily, EquipmentType, rules};
use solite_core::home::Home;
use solite_core::live::EngineEvent;
use solite_core::settings;

mod category_table;

use category_table::{Contracts, Meaning, Points, contracts, meanings};

// ---------------------------------------------------------------- the snapshot and its extractor

/// The string unions taken from Sowel, with the file each is in.
const UNIONS: [(&str, &str); 10] = [
    ("EquipmentType", "src/shared/types.ts"),
    ("EquipmentFamily", "src/shared/types.ts"),
    ("DataType", "src/shared/types.ts"),
    ("DataCategory", "src/shared/types.ts"),
    ("OrderCategory", "src/shared/types.ts"),
    ("DeviceStatus", "src/shared/types.ts"),
    ("PowerSource", "src/shared/types.ts"),
    ("DeviceSource", "src/shared/types.ts"),
    ("TimezoneSource", "src/core/timezone.ts"),
    ("UserRole", "src/shared/types.ts"),
];

/// The interfaces whose fields are taken from Sowel's `types.ts` (with those they extend).
const INTERFACES: [&str; 26] = [
    "ComputedDataEntry",
    "Device",
    "DeviceWithDetails",
    "DeviceData",
    "DeviceOrder",
    "Zone",
    "ZoneWithChildren",
    "ZoneAggregatedData",
    "Mode",
    "ModeWithDetails",
    "ZoneModeImpact",
    "DashboardWidget",
    "Equipment",
    "EquipmentWithDetails",
    "DataBinding",
    "DataBindingWithValue",
    "HistoryPoint",
    "HistoryQueryResult",
    "OrderBinding",
    "OrderBindingWithDetails",
    "RecipeInfo",
    "RecipeSlotDef",
    "RecipeInstance",
    "RecipeLogEntry",
    "User",
    "UserPreferences",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    /// The Sowel commit the snapshot was taken from.
    commit: String,
    unions: BTreeMap<String, BTreeSet<String>>,
    interfaces: BTreeMap<String, BTreeSet<String>>,
    slot_types: BTreeSet<String>,
    events: BTreeSet<String>,
    settings: BTreeSet<String>,
    /// `GET /api/v1/zones/:`: the method in capitals, a parameter written `:`.
    routes: BTreeSet<String>,
    /// Sowel's `DATA_CATEGORIES` and `ORDER_CATEGORIES`: what each category means.
    data_meanings: BTreeMap<String, Meaning>,
    order_meanings: BTreeMap<String, Meaning>,
    /// Sowel's `EQUIPMENT_CONTRACTS`; empty for a Sowel that has none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    contracts: Contracts,
}

/// The text with its `//` and `/* */` comments removed, string literals kept whole.
fn strip_comments(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut quote: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
            continue;
        }
        if c == '"' || c == '\'' || c == '`' {
            quote = Some(c);
        }
        out.push(c);
        i += 1;
    }
    out
}

/// The `"..."` literals of a text.
fn literals(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('"') else { break };
        out.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    out
}

/// The body of `export type <name> = ... ;` (comments already stripped).
fn union_body<'a>(text: &'a str, name: &str) -> Result<&'a str, String> {
    let head = format!("export type {name} =");
    let start = text
        .find(&head)
        .ok_or_else(|| format!("union {name} not found"))?
        + head.len();
    let end = text[start..]
        .find(';')
        .ok_or_else(|| format!("union {name} has no end"))?;
    Ok(&text[start..start + end])
}

/// The string values of a union.
fn union_values(text: &str, name: &str) -> Result<BTreeSet<String>, String> {
    let values: BTreeSet<String> = literals(union_body(text, name)?).into_iter().collect();
    if values.is_empty() {
        return Err(format!("union {name} has no string value"));
    }
    Ok(values)
}

/// The body of `export interface <name> ... { ... }` and the names it extends.
fn interface_body<'a>(text: &'a str, name: &str) -> Result<(&'a str, Vec<String>), String> {
    let head = format!("export interface {name} ");
    let start = text
        .find(&head)
        .ok_or_else(|| format!("interface {name} not found"))?
        + head.len();
    let open = start
        + text[start..]
            .find('{')
            .ok_or_else(|| format!("interface {name} has no body"))?;
    let extends: Vec<String> = text[start..open]
        .trim()
        .strip_prefix("extends")
        .map(|list| {
            list.split(',')
                .map(|n| n.split('<').next().unwrap_or("").trim().to_string())
                .filter(|n| !n.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut depth = 0usize;
    for (offset, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok((&text[open + 1..open + offset], extends));
                }
            }
            _ => {}
        }
    }
    Err(format!("interface {name} is not closed"))
}

/// The top-level field names of an interface, with those of the interfaces it extends.
fn interface_fields(text: &str, name: &str) -> Result<BTreeSet<String>, String> {
    let (body, extends) = interface_body(text, name)?;
    let mut fields = BTreeSet::new();
    for parent in extends {
        fields.extend(interface_fields(text, &parent)?);
    }
    // A field starts a statement at depth 0 of the body: `name:` or `name?:`.
    let mut depth = 0i32;
    let mut statement = String::new();
    let mut previous = ' ';
    for c in body.chars() {
        match c {
            '{' | '(' | '[' | '<' => depth += 1,
            // The `>` of an arrow (`=>`) closes nothing.
            '>' if previous == '=' => {}
            '}' | ')' | ']' | '>' => depth -= 1,
            _ => {}
        }
        previous = c;
        if depth == 0 && (c == ';' || c == '\n' || c == ',') {
            take_field(&statement, &mut fields);
            statement.clear();
        } else if depth == 0 || !statement.contains(':') {
            statement.push(c);
        }
    }
    take_field(&statement, &mut fields);
    if fields.is_empty() {
        return Err(format!("interface {name} has no field"));
    }
    Ok(fields)
}

fn take_field(statement: &str, fields: &mut BTreeSet<String>) {
    let statement = statement.trim().trim_start_matches("readonly ").trim();
    let Some(colon) = statement.find(':') else {
        return;
    };
    let name = statement[..colon].trim().trim_end_matches('?');
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        fields.insert(name.to_string());
    }
}

/// The literal values of one field's type in an interface (`RecipeSlotDef.type`).
fn field_literals(text: &str, interface: &str, field: &str) -> Result<BTreeSet<String>, String> {
    let (body, _) = interface_body(text, interface)?;
    let head = format!("\n  {field}:");
    let start = body
        .find(&head)
        .ok_or_else(|| format!("{interface}.{field} not found"))?
        + head.len();
    let end = body[start..].find(';').unwrap_or(body.len() - start);
    let values: BTreeSet<String> = literals(&body[start..start + end]).into_iter().collect();
    if values.is_empty() {
        return Err(format!("{interface}.{field} has no literal"));
    }
    Ok(values)
}

/// The `type` of every member of `EngineEvent`.
fn engine_events(text: &str) -> Result<BTreeSet<String>, String> {
    let head = "export type EngineEvent =";
    let start = text.find(head).ok_or("union EngineEvent not found")? + head.len();
    let end = text[start..]
        .find("\nexport ")
        .unwrap_or(text.len() - start);
    let body = &text[start..start + end];
    let mut events = BTreeSet::new();
    let mut rest = body;
    while let Some(at) = rest.find("type: \"") {
        let after = &rest[at + 7..];
        let Some(close) = after.find('"') else { break };
        events.insert(after[..close].to_string());
        rest = &after[close..];
    }
    if events.is_empty() {
        return Err("EngineEvent has no member".into());
    }
    Ok(events)
}

/// The `"home.<word>"` literals of a file, translation keys left out (an argument of `t(`, as
/// Sowel's interface writes `t("home.welcome")`).
fn settings_keys(text: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("\"home.") {
        let start = from + at;
        let after = &text[start + 1..];
        from = start + 1;
        let Some(end) = after.find('"') else { break };
        let literal = &after[..end];
        let word = &literal["home.".len()..];
        if word.is_empty() || !word.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let before = text[..start].trim_end();
        if before.ends_with("t(") {
            continue;
        }
        keys.insert(literal.to_string());
    }
    keys
}

/// The routes of a file: `app.<method>[<...>](\n "<path>"`, as `METHOD /path/:`.
fn routes_of(text: &str) -> BTreeSet<String> {
    let mut routes = BTreeSet::new();
    let mut rest = text;
    while let Some(at) = rest.find("app.") {
        rest = &rest[at + 4..];
        let method: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        if !matches!(method.as_str(), "get" | "post" | "put" | "delete" | "patch") {
            continue;
        }
        let mut tail = rest[method.len()..].trim_start();
        if tail.starts_with('<') {
            let mut depth = 0i32;
            let mut end = 0;
            for (i, c) in tail.char_indices() {
                match c {
                    '<' => depth += 1,
                    '>' => {
                        depth -= 1;
                        if depth == 0 {
                            end = i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            tail = tail[end..].trim_start();
        }
        let Some(tail) = tail.strip_prefix('(') else {
            continue;
        };
        let tail = tail.trim_start();
        let Some(path) = tail.strip_prefix('"').and_then(|t| t.split('"').next()) else {
            continue;
        };
        routes.insert(route_key(&method.to_uppercase(), path));
    }
    routes
}

/// `METHOD /path/:`, every parameter written `:`.
fn route_key(method: &str, path: &str) -> String {
    let path: Vec<&str> = path
        .split('/')
        .map(|s| if s.starts_with(':') { ":" } else { s })
        .collect();
    format!("{method} {}", path.join("/"))
}

/// The files under a folder whose name ends in `.ts` or `.tsx`, tests left out.
fn ts_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            ts_files(&path, out);
        } else {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let source = name.ends_with(".ts") || name.ends_with(".tsx");
            let test = name.contains(".test.") || name.ends_with(".d.ts");
            if source && !test {
                out.push(path);
            }
        }
    }
    out.sort();
}

fn read(repo: &Path, file: &str) -> Result<String, String> {
    let path = repo.join(file);
    fs::read_to_string(&path)
        .map(|t| strip_comments(&t))
        .map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// The snapshot of a Sowel repository.
fn extract(repo: &Path) -> Result<Snapshot, String> {
    let types = read(repo, "src/shared/types.ts")?;
    let mut unions = BTreeMap::new();
    for (name, file) in UNIONS {
        let text = if file == "src/shared/types.ts" {
            types.clone()
        } else {
            read(repo, file)?
        };
        unions.insert(
            name.to_string(),
            union_values(&text, name).map_err(|e| format!("{file}: {e}"))?,
        );
    }
    let mut interfaces = BTreeMap::new();
    for name in INTERFACES {
        interfaces.insert(
            name.to_string(),
            interface_fields(&types, name).map_err(|e| format!("src/shared/types.ts: {e}"))?,
        );
    }
    let slot_types = field_literals(&types, "RecipeSlotDef", "type")
        .map_err(|e| format!("src/shared/types.ts: {e}"))?;
    let events = engine_events(&types).map_err(|e| format!("src/shared/types.ts: {e}"))?;
    // The settings keys are those of the engine and of Sowel's interface (which writes
    // `home.name`); the routes are the engine's.
    let mut files = Vec::new();
    ts_files(&repo.join("src"), &mut files);
    ts_files(&repo.join("ui/src"), &mut files);
    let mut settings = BTreeSet::new();
    let mut routes = BTreeSet::new();
    for file in &files {
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        let text = strip_comments(&text);
        settings.extend(settings_keys(&text));
        if file.starts_with(repo.join("src/api")) {
            routes.extend(routes_of(&text));
        }
    }
    if settings.is_empty() || routes.is_empty() {
        return Err(format!(
            "{}: no settings key or no route found",
            repo.join("src").display()
        ));
    }
    let table = read(repo, "src/shared/category-table.ts")?;
    let rules = |name: &str, union: &str| {
        let out =
            meanings(&table, name).map_err(|e| format!("src/shared/category-table.ts: {e}"))?;
        // Sowel's table is exhaustive: a category the reader missed fails here.
        let read: BTreeSet<String> = out.keys().cloned().collect();
        if unions.get(union) != Some(&read) {
            return Err(format!(
                "src/shared/category-table.ts: {name} does not list the values of {union}"
            ));
        }
        Ok(out)
    };
    let data_meanings = rules("DATA_CATEGORIES", "DataCategory")?;
    let order_meanings = rules("ORDER_CATEGORIES", "OrderCategory")?;
    let file = "src/shared/equipment-contracts.ts";
    let contracts = if repo.join(file).is_file() {
        let out = contracts(&read(repo, file)?).map_err(|e| format!("{file}: {e}"))?;
        // Sowel's record is exhaustive: a type the reader missed fails here.
        if unions.get("EquipmentType") != Some(&out.keys().cloned().collect()) {
            return Err(format!("{file}: does not list the values of EquipmentType"));
        }
        out
    } else {
        Contracts::new()
    };
    let commit = fs::read_to_string(repo.join(".git/HEAD"))
        .ok()
        .and_then(|head| {
            let head = head.trim();
            match head.strip_prefix("ref: ") {
                Some(reference) => fs::read_to_string(repo.join(".git").join(reference)).ok(),
                None => Some(head.to_string()),
            }
        })
        .map(|c| c.trim().chars().take(8).collect())
        .unwrap_or_else(|| "unknown".into());
    Ok(Snapshot {
        commit,
        unions,
        interfaces,
        slot_types,
        events,
        settings,
        routes,
        data_meanings,
        order_meanings,
        contracts,
    })
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn snapshot_path() -> PathBuf {
    root().join("contract/sowel-snapshot.json")
}

/// A folder checked to be a Sowel repository (it has `src/shared/types.ts`).
fn checked_repo(path: PathBuf) -> Result<PathBuf, String> {
    if path.join("src/shared/types.ts").is_file() {
        Ok(path)
    } else {
        Err(format!(
            "SOWEL_REPO: {} has no src/shared/types.ts",
            path.display()
        ))
    }
}

/// The Sowel repository, when present: `SOWEL_REPO`, else `../sowel` beside this repository.
/// `SOWEL_REPO` set to a folder that is not one is an error, never a silent skip.
fn sowel_repo() -> Result<Option<PathBuf>, String> {
    if let Ok(given) = std::env::var("SOWEL_REPO") {
        return checked_repo(PathBuf::from(given)).map(Some);
    }
    // `../sowel` absent: checked against the snapshot only. Present but not a Sowel repository
    // (its `types.ts` moved): an error, never a silent skip.
    let beside = root().join("../sowel");
    if !beside.is_dir() {
        return Ok(None);
    }
    checked_repo(beside).map(Some)
}

/// What differs between two snapshots, one line each (the commit left out).
fn differences(old: &Snapshot, new: &Snapshot) -> Vec<String> {
    fn sets(
        kind: &str,
        old: &BTreeMap<String, BTreeSet<String>>,
        new: &BTreeMap<String, BTreeSet<String>>,
        out: &mut Vec<String>,
    ) {
        for (name, values) in new {
            let before = old.get(name).cloned().unwrap_or_default();
            set(&format!("{kind} {name}"), &before, values, out);
        }
    }
    fn set(kind: &str, old: &BTreeSet<String>, new: &BTreeSet<String>, out: &mut Vec<String>) {
        for added in new.difference(old) {
            out.push(format!("{kind}: + {added}"));
        }
        for removed in old.difference(new) {
            out.push(format!("{kind}: - {removed}"));
        }
    }
    let mut out = Vec::new();
    sets("union", &old.unions, &new.unions, &mut out);
    sets("interface", &old.interfaces, &new.interfaces, &mut out);
    set("slot types", &old.slot_types, &new.slot_types, &mut out);
    set("events", &old.events, &new.events, &mut out);
    set("settings", &old.settings, &new.settings, &mut out);
    set("routes", &old.routes, &new.routes, &mut out);
    if !new.contracts.is_empty() {
        let empty = BTreeMap::new();
        let types: BTreeSet<&String> = old.contracts.keys().chain(new.contracts.keys()).collect();
        for kind in types {
            let before = old.contracts.get(kind).unwrap_or(&empty);
            let after = new.contracts.get(kind).unwrap_or(&empty);
            let roles: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
            for role in roles {
                let (was, is) = (before.get(role), after.get(role));
                if was != is {
                    out.push(format!("contract {kind}.{role}: {was:?} became {is:?}"));
                }
            }
        }
    }
    for (kind, old, new) in [
        ("data category", &old.data_meanings, &new.data_meanings),
        ("order category", &old.order_meanings, &new.order_meanings),
    ] {
        for (name, meaning) in new {
            // A category added or removed is already told by its union.
            if let Some(before) = old.get(name).filter(|before| *before != meaning) {
                out.push(format!("{kind} {name}: {before:?} became {meaning:?}"));
            }
        }
    }
    out
}

/// What the strict mode makes of the differences between the snapshot and Sowel: failures.
fn drift_failures(strict: bool, drift: &[String]) -> Vec<String> {
    if !strict {
        return Vec::new();
    }
    drift
        .iter()
        .map(|line| format!("Sowel moved: {line}"))
        .collect()
}

/// What to do first when the clone beside this repository is older than the snapshot: the names it
/// lacks are no deviation. Nothing when `git` cannot tell (`None`), which is the usual advice.
fn older_clone(repo: &Path, commit: &str) -> Option<String> {
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .ok()?;
        Some(out.status.success())
    };
    git(&["rev-parse", "--verify", "--quiet", "HEAD"]).filter(|ok| *ok)?;
    let holds = git(&["merge-base", "--is-ancestor", commit, "HEAD"])?;
    (!holds).then(|| {
        format!(
            "{} does not hold the snapshot's commit {commit}, it is older or on another branch: \
             pull Sowel's main there first, then run the test again.\n",
            repo.display()
        )
    })
}

const REFRESH: &str = "align Solite or list the difference in docs/sowel-subset.md, then rewrite the snapshot: SOWEL_REPO=<Sowel's repository at main> SOWEL_SNAPSHOT=write cargo test -p solite-core --features script-recipes --test sowel_contract";

// ---------------------------------------------------------------- Solite's side

/// One name Solite has, of one kind, to be found in Sowel's set or in the deviations.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    kind: String,
    name: String,
}

fn name(kind: &str, name: &str) -> Name {
    Name {
        kind: kind.into(),
        name: name.into(),
    }
}

/// The files in memory, for the impacts of a mode, the dashboard's widgets and the accounts (the
/// home keeps a handle on its storage).
#[derive(Default)]
struct OneFile(std::sync::Mutex<BTreeMap<String, String>>);

impl solite_core::engine::Storage for OneFile {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().map_err(|e| e.to_string())?.get(name).cloned())
    }

    fn write(
        &self,
        name: &str,
        next: &mut dyn FnMut() -> std::io::Result<Option<String>>,
    ) -> Result<(), String> {
        let mut text = String::new();
        while let Some(chunk) = next().map_err(|e| e.to_string())? {
            text.push_str(&chunk);
        }
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .insert(name.to_string(), text);
        Ok(())
    }

    fn locate(&self, name: &str) -> String {
        name.to_string()
    }
}

fn counter() -> impl FnMut(&mut [u8]) -> Result<(), String> {
    let mut n = 0u32;
    move |buffer: &mut [u8]| {
        n += 1;
        buffer.fill(0x5A);
        buffer[..4].copy_from_slice(&n.to_be_bytes());
        Ok(())
    }
}

const T0: u64 = 1_795_252_323_120;

fn call(home: &mut Home, method: &str, path: &str, body: &str) -> Response {
    handle(
        home,
        &Request {
            method,
            path,
            host: Some("127.0.0.1:8080"),
            port: 8080,
            reach: Reach::Loopback,
            content_type: Some("application/json"),
            authorization: None,
            content_length: None,
            body: body.as_bytes(),
        },
        T0 + 2000,
        &mut counter(),
    )
}

fn json(response: Response) -> Value {
    let body = response.body.expect("a body");
    serde_json::from_str(&body).expect("JSON")
}

fn keys(value: &Value) -> BTreeSet<String> {
    value
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

/// Every field name Solite writes, as `Interface.field`, from real answers of the API, and the
/// recipe slot types it declares.
fn solite_fields() -> (BTreeMap<String, BTreeSet<String>>, BTreeSet<String>) {
    let mut devices = Devices::new();
    let mut random = counter();
    let th = [0, 0x12, 0x4B, 0, 0x12, 0x34, 0x56, 0x78];
    let relay = [0, 0x12, 0x4B, 0, 0x12, 0x34, 0x56, 0x7A];
    devices
        .identified(th, Some("eWeLink"), Some("TH01"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(th, &[0x0001, 0x0405, 0x0402, 0x0406], T0, &mut random)
        .unwrap();
    devices
        .identified(relay, Some("SONOFF"), Some("ZBMINIR2"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(relay, &[0x0006, 0x0008], T0, &mut random)
        .unwrap();
    // A metering plug (spec 096): an energy meter on it has Sowel's `computedData`.
    let plug = [0, 0x12, 0x4B, 0, 0x12, 0x34, 0x56, 0x7B];
    devices
        .identified(plug, Some("TEST"), Some("PLG01"), T0, &mut random)
        .unwrap();
    devices
        .reporting_configured(plug, &[0x0006, 0x0702, 0x0B04], T0, &mut random)
        .unwrap();
    let ids: Vec<String> = devices
        .list()
        .iter()
        .map(|d| d.device.id.to_string())
        .collect();
    let mut home = Home::from_devices(devices, T0);
    let mut fields: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut slot_types = BTreeSet::new();
    let mut add = |interface: &str, value: &Value| {
        fields
            .entry(interface.to_string())
            .or_default()
            .extend(keys(value));
    };

    let device = json(call(
        &mut home,
        "GET",
        &format!("/api/v1/devices/{}", ids[1]),
        "",
    ));
    add("DeviceWithDetails", &device);
    for data in device["data"].as_array().expect("data") {
        add("DeviceData", data);
    }
    for order in device["orders"].as_array().expect("orders") {
        add("DeviceOrder", order);
    }

    let zone = json(call(
        &mut home,
        "POST",
        "/api/v1/zones",
        r#"{"name":"Garage","description":"d","icon":"car"}"#,
    ));
    let zone_id = zone["id"].as_str().expect("an id").to_string();
    add("Zone", &zone);
    let tree = json(call(&mut home, "GET", "/api/v1/zones", ""));
    for root in tree.as_array().expect("a tree") {
        add("ZoneWithChildren", root);
    }

    let mode = json(call(
        &mut home,
        "POST",
        "/api/v1/modes",
        r#"{"name":"Night","icon":"moon","description":"d","group":"Time"}"#,
    ));
    let mode_id = mode["id"].as_str().expect("an id").to_string();
    let activated = call(
        &mut home,
        "POST",
        &format!("/api/v1/modes/{mode_id}/activate"),
        "",
    );
    assert_eq!(activated.status, 200);
    // Spec 071: an impact of each action type, through the routes.
    home.set_impact_storage(std::sync::Arc::new(OneFile::default()));
    let put_body = r#"{"actions":[{"type":"order","equipmentId":"e","orderAlias":"state","value":false},{"type":"recipe_toggle","instanceId":"i","enabled":true},{"type":"recipe_params","instanceId":"i","params":{"a":1}}]}"#;
    let impact = json(call(
        &mut home,
        "PUT",
        &format!("/api/v1/modes/{mode_id}/impacts/{zone_id}"),
        put_body,
    ));
    add("ZoneModeImpact", &impact);
    // `ZoneModeImpactAction` is a union of three shapes, not an interface: its field names are
    // checked in `tests/mode_impacts.rs`.
    let modes = json(call(&mut home, "GET", "/api/v1/modes", ""));
    for mode in modes.as_array().expect("modes") {
        add("ModeWithDetails", mode);
        let mut plain = mode.clone();
        plain.as_object_mut().expect("an object").remove("impacts");
        add("Mode", &plain);
    }

    let body = format!(
        r#"{{"name":"Light","type":"light_onoff","zoneId":"{zone_id}","deviceIds":["{}"],"icon":"i","description":"d"}}"#,
        ids[1]
    );
    let created = json(call(&mut home, "POST", "/api/v1/equipments", &body));
    let equipment_id = created["id"].as_str().expect("an id").to_string();
    let body = format!(
        r#"{{"name":"Sensor","type":"sensor","zoneId":"{zone_id}","deviceIds":["{}"]}}"#,
        ids[0]
    );
    let sensor = json(call(&mut home, "POST", "/api/v1/equipments", &body));
    // Spec 116: a temperature read by the sensor is recorded, and the series route answers it in
    // Sowel's `HistoryQueryResult` and `HistoryPoint` (`category` is added by Sowel's route, not by
    // its type: left out here). The aggregated answers carry `min` and `max`.
    home.history_set_ready(T0 + 1000, None);
    let reading = solite_core::radio::MeasureEvent {
        sender: solite_core::radio::Sender::Eui64(th),
        endpoint: 1,
        measures: vec![solite_core::radio::measures::Measure {
            kind: "temperature",
            value: solite_core::radio::measures::Value::Number(21.5),
            unit: "°C",
            device_value: None,
        }],
    };
    home.measures(&reading, T0 + 1000, &mut counter())
        .expect("a reading");
    let sensor_id = sensor["id"].as_str().expect("an id").to_string();
    for aggregation in ["raw", "1h"] {
        let series = json(call(
            &mut home,
            "GET",
            &format!("/api/v1/history/{sensor_id}/temperature?from=-6h&aggregation={aggregation}"),
            "",
        ));
        let mut answer = series.clone();
        answer
            .as_object_mut()
            .expect("an object")
            .remove("category");
        add("HistoryQueryResult", &answer);
        let points = series["points"].as_array().expect("points");
        assert!(!points.is_empty(), "{series}");
        for point in points {
            add("HistoryPoint", point);
        }
    }
    let spark = json(call(
        &mut home,
        "GET",
        &format!("/api/v1/history/sparkline/{sensor_id}/temperature"),
        "",
    ));
    assert!(spark["values"].is_array(), "{spark}");
    let body = format!(
        r#"{{"name":"Meter","type":"energy_meter","zoneId":"{zone_id}","deviceIds":["{}"]}}"#,
        ids[2]
    );
    let meter = json(call(&mut home, "POST", "/api/v1/equipments", &body));
    let meter_id = meter["id"].as_str().expect("an id").to_string();
    let metered = json(call(
        &mut home,
        "GET",
        &format!("/api/v1/equipments/{meter_id}"),
        "",
    ));
    let computed = metered["computedData"].as_array().expect("computedData");
    assert_eq!(computed.len(), 4, "{metered}");
    for entry in computed {
        add("ComputedDataEntry", entry);
    }
    let details = json(call(
        &mut home,
        "GET",
        &format!("/api/v1/equipments/{equipment_id}"),
        "",
    ));
    for value in [&details, &sensor, &metered] {
        add("EquipmentWithDetails", value);
        for binding in value["dataBindings"].as_array().expect("data bindings") {
            add("DataBindingWithValue", binding);
        }
        for binding in value["orderBindings"].as_array().expect("order bindings") {
            add("OrderBindingWithDetails", binding);
        }
    }

    // Spec 091: a gate and a pool cover have a virtual first binding, with Sowel's fields; an empty
    // `deviceId` or `deviceDataId` and the type `enum` are for their category only.
    for kind in ["gate", "pool_cover"] {
        let body = format!(r#"{{"name":"V","type":"{kind}","zoneId":"{zone_id}"}}"#);
        let made = json(call(&mut home, "POST", "/api/v1/equipments", &body));
        let id = made["id"].as_str().expect("an id").to_string();
        let seen = json(call(
            &mut home,
            "GET",
            &format!("/api/v1/equipments/{id}"),
            "",
        ));
        for binding in seen["dataBindings"].as_array().expect("data bindings") {
            add("DataBindingWithValue", binding);
            let category = binding["category"].as_str().expect("a category");
            let empty = binding["deviceId"] == "" || binding["deviceDataId"] == "";
            let word = binding["type"] == "enum";
            assert!(
                !(empty || word) || VIRTUAL_CATEGORIES.contains(&category),
                "only a virtual binding has an empty id or the type enum: {binding}"
            );
        }
    }

    // Spec 075: a widget of each kind, through the routes (the storage is set above).
    let body = format!(
        r#"{{"type":"equipment","equipmentId":"{equipment_id}","label":"Lamp","icon":"sun","config":{{"visibleBindings":["state"],"timed":false}}}}"#
    );
    let widget = call(&mut home, "POST", "/api/v1/dashboard/widgets", &body);
    assert_eq!(widget.status, 201, "{:?}", widget.body);
    add("DashboardWidget", &json(widget));
    let body = format!(r#"{{"type":"zone","zoneId":"{zone_id}","family":"lights"}}"#);
    let widget = call(&mut home, "POST", "/api/v1/dashboard/widgets", &body);
    assert_eq!(widget.status, 201, "{:?}", widget.body);
    add("DashboardWidget", &json(widget));
    let widgets = json(call(&mut home, "GET", "/api/v1/dashboard/widgets", ""));
    for widget in widgets.as_array().expect("widgets") {
        add("DashboardWidget", widget);
    }

    // Spec 077: the accounts, through the routes (the storage is set above): the first account's
    // `User` and one made through `POST /users`, as `GET /users` and `GET /me` answer them.
    home.load_auth(Some(solite_core::auth::Account {
        id: solite_core::devices::Id::from_random([0x11; 16]),
        username: "admin".into(),
        display_name: "Owner".into(),
        language: solite_core::auth::Language::En,
        created_at: T0,
        password: solite_core::auth::PasswordHash::new("correct horse battery", [7; 16]),
    }));
    let body = r#"{"username":"lea","password":"correct horse battery","displayName":"Lea"}"#;
    let made = call(&mut home, "POST", "/api/v1/users", body);
    assert_eq!(made.status, 201, "{:?}", made.body);
    let made = json(made);
    add("User", &made);
    add("UserPreferences", &made["preferences"]);
    let users = json(call(&mut home, "GET", "/api/v1/users", ""));
    for user in users.as_array().expect("users") {
        add("User", user);
        add("UserPreferences", &user["preferences"]);
    }
    let me = json(call(&mut home, "GET", "/api/v1/me", ""));
    add("User", &me);

    let aggregation = json(call(&mut home, "GET", "/api/v1/zones/aggregation", ""));
    for (_, data) in aggregation.as_object().expect("a map") {
        add("ZoneAggregatedData", data);
    }

    // `motion-light` is a script recipe (spec 046): loaded as the boot loads an installed file.
    let clock: solite_core::recipes::ScriptClock = std::sync::Arc::new(|| 0);
    let mut task = solite_core::recipes::task::RecipeTask::new(
        solite_core::recipes::runners::RecipeRunners::for_engine(home.recipes()),
        solite_core::recipes::task::TaskClocks {
            wall: std::sync::Arc::new(|| T0 + 2000),
            mono: std::sync::Arc::new(|| T0 + 2000),
        },
        None,
    );
    home.load_script_recipe(
        task.runners_mut(),
        include_str!("../../../recipes/scripts/motion-light.js"),
        std::sync::Arc::new(solite_core::recipes::script::SystemRuntimes),
        clock,
    )
    .expect("the motion-light script loads");
    let recipes = json(call(&mut home, "GET", "/api/v1/recipes", ""));
    for recipe in recipes.as_array().expect("recipes") {
        add("RecipeInfo", recipe);
        for slot in recipe["slots"].as_array().expect("slots") {
            add("RecipeSlotDef", slot);
            if let Some(kind) = slot["type"].as_str() {
                slot_types.insert(kind.to_string());
            }
        }
    }
    let body = format!(
        r#"{{"recipeId":"motion-light","params":{{"zone":"{zone_id}","lights":["{equipment_id}"]}}}}"#
    );
    // An instance write is the recipes' task's: run here, on this thread.
    let request = Request {
        method: "POST",
        path: "/api/v1/recipe-instances",
        host: Some("127.0.0.1:8080"),
        port: 8080,
        reach: Reach::Loopback,
        content_type: Some("application/json"),
        authorization: None,
        content_length: None,
        body: body.as_bytes(),
    };
    let instance =
        match solite_core::api::handle_stream(&mut home, &request, T0 + 2000, &mut counter()) {
            solite_core::api::Reply::RecipeWrite(ticket) => task.serve_write(
                &solite_core::recipes::locked_host::Exclusive::new(&mut home),
                ticket,
            ),
            other => panic!("not a recipe write: {other:?}"),
        };
    assert_eq!(instance.status, 201, "{:?}", instance.body);
    let instance = json(instance);
    add("RecipeInstance", &instance);
    let instance_id = instance["id"].as_str().expect("an id").to_string();
    let log = json(call(
        &mut home,
        "GET",
        &format!("/api/v1/recipe-instances/{instance_id}/log"),
        "",
    ));
    let entries = log.as_array().expect("a log");
    assert!(!entries.is_empty(), "a log entry to read");
    for entry in entries {
        add("RecipeLogEntry", entry);
    }
    (fields, slot_types)
}

/// An equipment with all of Sowel's optional fields, read and written back by Solite.
const EQUIPMENT_WITH_EVERY_FIELD: &str = r#"[{"id":"7b1e3f0a-1c2d-4e5f-8a9b-0c1d2e3f4a5b","name":"Plug","zoneId":"00000000-0000-0000-0000-000000000001","type":"switch","icon":"plug","description":"d","enabled":true,"createdAt":"2026-11-24T10:00:00.000Z","updatedAt":"2026-11-24T10:00:00.000Z","energyProfile":{"class":"deferrable","nominalPowerW":2000,"minOnS":600,"minOffS":600},"requireConfirmation":true,"trackOrderOutcome":false,"meteringParentId":"8b1e3f0a-1c2d-4e5f-8a9b-0c1d2e3f4a5b","separateSupply":false,"localProduction":false,"family":"climate","plugInHybrid":false,"usualVehicleId":"9b1e3f0a-1c2d-4e5f-8a9b-0c1d2e3f4a5b","solarProfile":{"planes":[{"tiltDeg":30,"azimuthDeg":180,"peakWc":3000}]},"invertDirection":false,"timedCommand":{"alias":"state","value":true,"revertValue":false,"durationMs":60000},"dataBindings":[],"orderBindings":[]}]"#;

fn solite_equipment_keys() -> BTreeSet<String> {
    let list = solite_core::equipments::parse_list(EQUIPMENT_WITH_EVERY_FIELD).expect("parsed");
    let value = serde_json::to_value(&list[0].equipment).expect("serialised");
    keys(&value)
}

/// Solite's names of each kind, from its code.
fn solite_names() -> Vec<Name> {
    let mut names = Vec::new();
    for family in EquipmentFamily::ALL {
        names.push(name("union EquipmentFamily", family.as_str()));
    }
    for value in ValueType::ALL {
        names.push(name("union DataType", value.as_str()));
    }
    for status in DeviceStatus::ALL {
        names.push(name("union DeviceStatus", status.as_str()));
    }
    for source in PowerSource::ALL {
        names.push(name("union PowerSource", source.as_str()));
    }
    for role in [
        solite_core::auth::Role::Admin,
        solite_core::auth::Role::Standard,
    ] {
        names.push(name("union UserRole", role.as_str()));
    }
    for category in data_categories() {
        names.push(name("union DataCategory", &category));
    }
    for category in order_categories() {
        names.push(name("union OrderCategory", &category));
    }
    for event in EngineEvent::NAMES {
        names.push(name("event", event));
    }
    for key in settings::KEYS {
        names.push(name("setting", key));
    }
    // The home's routes and the setup hotspot's three (spec 101).
    for (method, path) in ROUTES.iter().chain(solite_core::portal::ROUTES) {
        names.push(name("route", &route_key(method, path)));
    }
    let (fields, slot_types) = solite_fields();
    assert!(!slot_types.is_empty(), "the recipes declare slot types");
    for (interface, fields) in fields {
        for field in fields {
            names.push(name("field", &format!("{interface}.{field}")));
        }
    }
    for kind in slot_types {
        names.push(name("slot type", &kind));
    }
    for field in solite_equipment_keys() {
        names.push(name("field", &format!("Equipment.{field}")));
    }
    names
}

/// The data categories the API serves: the catalog's, and that of the virtual bindings
/// (spec 091), which no device holds.
fn data_categories() -> BTreeSet<String> {
    catalog::all_data()
        .map(|d| d.category.to_string())
        .chain(VIRTUAL_CATEGORIES.iter().map(ToString::to_string))
        .collect()
}

/// The category of the virtual data bindings: the only one whose `deviceId` and
/// `deviceDataId` may be empty and whose `type` may be `enum`.
const VIRTUAL_CATEGORIES: [&str; 1] = ["opening_state"];

fn order_categories() -> BTreeSet<String> {
    catalog::all_orders()
        .map(|o| o.category.to_string())
        .collect()
}

/// Whether Sowel has this name.
fn sowel_has(sowel: &Snapshot, item: &Name) -> bool {
    if let Some(union) = item.kind.strip_prefix("union ") {
        return sowel
            .unions
            .get(union)
            .is_some_and(|v| v.contains(&item.name));
    }
    match item.kind.as_str() {
        "event" => sowel.events.contains(&item.name),
        "setting" => sowel.settings.contains(&item.name),
        "route" => sowel.routes.contains(&item.name),
        "slot type" => sowel.slot_types.contains(&item.name),
        "field" => {
            let Some((interface, field)) = item.name.split_once('.') else {
                return false;
            };
            sowel
                .interfaces
                .get(interface)
                .is_some_and(|f| f.contains(field))
        }
        _ => false,
    }
}

// ---------------------------------------------------------------- docs/sowel-subset.md

/// The first cells (backticks removed) of the table under each `## ` heading.
fn tables(text: &str) -> BTreeMap<String, Vec<Vec<String>>> {
    let mut out: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    let mut heading = String::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            heading = h.trim().to_string();
            continue;
        }
        let line = line.trim();
        if !line.starts_with('|') || line.starts_with("| -") || line.starts_with("|-") {
            continue;
        }
        let cells: Vec<String> = line
            .trim_matches('|')
            .split('|')
            .map(|c| c.trim().trim_matches('`').to_string())
            .collect();
        // The header row is the first of each table: kept apart by its plain first word.
        out.entry(heading.clone()).or_default().push(cells);
    }
    for rows in out.values_mut() {
        if !rows.is_empty() {
            rows.remove(0);
        }
    }
    out
}

fn subset_doc() -> String {
    fs::read_to_string(root().join("docs/sowel-subset.md")).expect("docs/sowel-subset.md")
}

/// A deviation: a Solite name Sowel does not have, kept by a decision.
#[derive(Debug, Clone)]
struct Deviation {
    kind: String,
    name: String,
    decision: String,
}

fn deviations(doc: &str) -> Vec<Deviation> {
    tables(doc)
        .remove("Deviations")
        .unwrap_or_default()
        .into_iter()
        .filter(|row| row.len() >= 3)
        .map(|row| Deviation {
            kind: row[0].clone(),
            name: row[1].clone(),
            decision: row[2].clone(),
        })
        .collect()
}

/// The failures of Solite's names against Sowel's: a name neither Sowel's nor a deviation; a
/// deviation row whose name Solite does not have, or Sowel has, or whose decision is not in
/// `decisions`.
fn check_names(
    solite: &[Name],
    sowel: &Snapshot,
    deviations: &[Deviation],
    decisions: &str,
) -> Vec<String> {
    let mut failures = Vec::new();
    let listed = |item: &Name| {
        deviations
            .iter()
            .any(|d| d.kind == item.kind && d.name == item.name)
    };
    for item in solite {
        if !sowel_has(sowel, item) && !listed(item) {
            failures.push(format!(
                "{} `{}`: not Sowel's, and not in the Deviations table of docs/sowel-subset.md",
                item.kind, item.name
            ));
        }
    }
    for row in deviations {
        let item = name(&row.kind, &row.name);
        if !solite.contains(&item) {
            failures.push(format!(
                "deviation row {} `{}`: Solite does not have it (stale row)",
                row.kind, row.name
            ));
        } else if sowel_has(sowel, &item) {
            failures.push(format!(
                "deviation row {} `{}`: Sowel has it, it is no deviation (stale row)",
                row.kind, row.name
            ));
        }
        if !decisions.contains(&format!("## {}:", row.decision)) {
            failures.push(format!(
                "deviation row {} `{}`: decision {} not in docs/decisions.md",
                row.kind, row.name, row.decision
            ));
        }
    }
    failures
}

/// The failures of the equipment types and fields Sowel has and Solite has not, but for those the
/// **Left out** table lists with a reason; a row Solite has, or Sowel has not, is stale.
fn check_left_out(
    kind: &str,
    what: &str,
    sowel: &BTreeSet<String>,
    solite: &BTreeSet<String>,
    rows: &[Vec<String>],
) -> Vec<String> {
    let mut failures = Vec::new();
    let listed: BTreeMap<&str, &str> = rows
        .iter()
        .filter(|row| row.len() >= 3 && row[0] == kind)
        .map(|row| (row[1].as_str(), row[2].as_str()))
        .collect();
    let prefix = if kind == "field" { "Equipment." } else { "" };
    for missing in sowel.difference(solite) {
        if !listed.contains_key(format!("{prefix}{missing}").as_str()) {
            failures.push(format!("{what} `{missing}` missing in Solite"));
        }
    }
    for (name, reason) in &listed {
        let short = name.strip_prefix(prefix).unwrap_or(name);
        if !sowel.contains(short) || solite.contains(short) {
            failures.push(format!(
                "Left out row {kind} `{name}`: Sowel does not have it, or Solite does (stale row)"
            ));
        }
        if reason.is_empty() {
            failures.push(format!("Left out row {kind} `{name}`: no reason"));
        }
    }
    failures
}

/// A row of **Former names**: a name Solite still has and Sowel renamed.
#[derive(Debug, Clone)]
struct Former {
    kind: String,
    name: String,
    now: String,
    issue: String,
}

fn former_names(doc: &str) -> Vec<Former> {
    tables(doc)
        .remove("Former names")
        .unwrap_or_default()
        .into_iter()
        .filter(|row| row.len() >= 4)
        .map(|row| Former {
            kind: row[0].clone(),
            name: row[1].clone(),
            now: row[2].clone(),
            issue: row[3].clone(),
        })
        .collect()
}

/// A former name must still be Solite's, no longer Sowel's, renamed to a name Sowel has, with the
/// issue that follows it.
fn check_former(solite: &[Name], sowel: &Snapshot, former: &[Former]) -> Vec<String> {
    let mut failures = Vec::new();
    for row in former {
        let old = name(&row.kind, &row.name);
        if !solite.contains(&old)
            || sowel_has(sowel, &old)
            || !sowel_has(sowel, &name(&row.kind, &row.now))
        {
            failures.push(format!(
                "Former names row {} `{}`: not Solite's, still Sowel's, or `{}` is not Sowel's (stale row)",
                row.kind, row.name, row.now
            ));
        }
        if !row.issue.starts_with('#') {
            failures.push(format!(
                "Former names row {} `{}`: no issue",
                row.kind, row.name
            ));
        }
    }
    failures
}

// ---------------------------------------------------------------- the meaning of the categories

/// What the box's booleans say when `true`, by Sowel's category: what its decoders do.
const WHEN_TRUE: [(&str, &str); 5] = [
    ("motion", "someone is there"),
    ("contact_door", "closed"),
    ("water_leak", "water detected"),
    ("smoke", "smoke detected"),
    ("on_off_state", "on"),
];

/// How the box's quantities accumulate: `energy` is the Wh since the previous report (spec 090).
const COUNTS: [(&str, &str); 1] = [("energy", "increment")];

/// The `generic` data, told apart by their key only (Sowel reads `battery_low` and `power_factor`
/// by it): Sowel's table promises nothing about them, so their type and unit are held here.
const GENERIC: [(&str, &str, Option<&str>); 4] = [
    ("tamper", "boolean", None),
    ("battery_low", "boolean", None),
    ("energy_total", "number", Some("kWh")),
    ("power_factor", "number", None),
];

fn catalog_data() -> Vec<DataSpec> {
    catalog::all_data()
        .chain((1..=8).filter_map(catalog::output_data))
        .copied()
        .collect()
}

fn catalog_orders() -> Vec<OrderSpec> {
    catalog::all_orders()
        .chain((1..=8).filter_map(catalog::output_order))
        .copied()
        .collect()
}

/// The failures of the catalogue against Sowel's table (spec 120): a type Sowel does not accept, a
/// unit that is not the category's (a missing one counts), a direction that is not the box's. A
/// unit kept on purpose is a row of **Meaning deviations** (category, key, unit or `none`, why).
fn check_meaning(
    sowel: &Snapshot,
    data: &[DataSpec],
    orders: &[OrderSpec],
    doc: &str,
) -> Vec<String> {
    let former = former_names(doc);
    let now = |kind: &str, category: &str| {
        former
            .iter()
            .find(|f| f.kind == kind && f.name == category)
            .map_or_else(|| category.to_string(), |f| f.now.clone())
    };
    let rows = tables(doc).remove("Meaning deviations").unwrap_or_default();
    let mut used = vec![false; rows.len()];
    let mut failures = BTreeSet::new();
    let lookup = |list: &[(&str, &'static str)], category: &str| {
        list.iter()
            .find(|(c, _)| *c == category)
            .map(|(_, v)| v.to_string())
    };
    for spec in data {
        let category = now("union DataCategory", spec.category);
        let value_type = spec.value_type.as_str();
        let what = format!("data `{}` (`{}`)", spec.key, spec.category);
        let Some(meaning) = sowel.data_meanings.get(&category) else {
            failures.insert(format!("{what}: no rule in Sowel's category table"));
            continue;
        };
        if !meaning.types.is_empty() && !meaning.types.iter().any(|t| t == value_type) {
            failures.insert(format!(
                "{what}: type {value_type}, Sowel accepts {}",
                meaning.types.join(", ")
            ));
        }
        if category == "generic" {
            if !GENERIC.contains(&(spec.key, value_type, spec.unit)) {
                failures.insert(format!(
                    "{what}: {value_type} in {:?} is not the generic data of this key",
                    spec.unit
                ));
            }
            continue;
        }
        let fits = match (&meaning.unit, spec.unit) {
            (None, None) => true,
            (Some(unit), Some(mine)) => mine == unit || meaning.accepts.contains(mine),
            _ => false,
        };
        if !fits {
            let mine = spec.unit.unwrap_or("none");
            let row = rows.iter().position(|r| {
                r.len() >= 4 && r[0] == spec.category && r[1] == spec.key && r[2] == mine
            });
            match row {
                Some(at) => used[at] = true,
                None => {
                    failures.insert(format!(
                        "{what}: unit {mine}, Sowel's is {}, and no row in Meaning deviations",
                        meaning.unit.as_deref().unwrap_or("none")
                    ));
                }
            }
        }
        if value_type == "boolean" && meaning.when_true != lookup(&WHEN_TRUE, &category) {
            failures.insert(format!(
                "{what}: `true` means {:?} to Sowel, {:?} to the box",
                meaning.when_true,
                lookup(&WHEN_TRUE, &category)
            ));
        }
        if meaning.counts != lookup(&COUNTS, &category) {
            failures.insert(format!(
                "{what}: Sowel counts {:?}, the box {:?}",
                meaning.counts,
                lookup(&COUNTS, &category)
            ));
        }
    }
    // The virtual bindings (spec 091) are no data of the catalogue: an `enum`.
    for category in VIRTUAL_CATEGORIES {
        let accepted = sowel
            .data_meanings
            .get(&now("union DataCategory", category))
            .is_some_and(|m| m.types.iter().any(|t| t == "enum"));
        if !accepted {
            failures.insert(format!("virtual `{category}`: Sowel accepts no enum"));
        }
    }
    for spec in orders {
        let category = now("union OrderCategory", spec.category);
        let value_type = spec.value_type.as_str();
        let what = format!("order `{}` (`{}`)", spec.key, spec.category);
        match sowel.order_meanings.get(&category) {
            None => {
                failures.insert(format!("{what}: no rule in Sowel's category table"));
            }
            Some(m) if !m.types.is_empty() && !m.types.iter().any(|t| t == value_type) => {
                failures.insert(format!(
                    "{what}: type {value_type}, Sowel accepts {}",
                    m.types.join(", ")
                ));
            }
            Some(_) => {}
        }
    }
    for (row, used) in rows.iter().zip(used) {
        if !used {
            failures.insert(format!(
                "Meaning deviations row {row:?}: the catalogue does not differ there (stale row)"
            ));
        }
    }
    failures.into_iter().collect()
}

/// The failures of the box's contracts against Sowel's (spec 127). A role the box has must read and
/// accept what Sowel's role of the same name does, no less and no more, the former names translated; a
/// role of Sowel's the box does not have, or one that differs, is in a row of **Contract differences** (types, roles,
/// why), which must differ for each of its types and roles.
fn check_contracts(sowel: &Snapshot, doc: &str) -> Vec<String> {
    if sowel.contracts.is_empty() {
        return Vec::new();
    }
    let former = former_names(doc);
    let now = |kind: &str, categories: &[&str]| -> BTreeSet<String> {
        categories
            .iter()
            .map(|category| {
                former
                    .iter()
                    .find(|f| f.kind == kind && f.name == *category)
                    .map_or_else(|| category.to_string(), |f| f.now.clone())
            })
            .collect()
    };
    let mut failures = Vec::new();
    // What differs, and how, by type and role.
    let mut found: BTreeMap<(String, String), String> = BTreeMap::new();
    for contract in &CONTRACTS {
        let kind = contract.kind.as_str().to_string();
        let Some(theirs) = sowel.contracts.get(&kind) else {
            failures.push(format!("contract {kind}: Sowel has none"));
            continue;
        };
        for role in contract.roles {
            // A role told by the device's keys alone has no category to compare.
            if role.data.is_empty() && role.orders.is_empty() {
                continue;
            }
            let mine = Points {
                data: now("union DataCategory", role.data),
                orders: now("union OrderCategory", role.orders),
            };
            // Both ways: a category one side alone reads or accepts is a difference.
            if theirs.get(role.role) != Some(&mine) {
                found.insert(
                    (kind.clone(), role.role.to_string()),
                    format!("{mine:?}, Sowel has {:?}", theirs.get(role.role)),
                );
            }
        }
        for role in theirs.keys() {
            if !contract.roles.iter().any(|r| r.role == role) {
                found.insert((kind.clone(), role.clone()), "missing in Solite".into());
            }
        }
    }
    let names = |cell: &str| -> Vec<String> {
        cell.split(',')
            .map(|n| n.trim().trim_matches('`').to_string())
            .collect()
    };
    let mut listed = BTreeSet::new();
    for row in tables(doc)
        .remove("Contract differences")
        .unwrap_or_default()
    {
        if row.len() < 3 || row[2].is_empty() {
            failures.push(format!("Contract differences row {row:?}: no reason"));
            continue;
        }
        for kind in names(&row[0]) {
            for role in names(&row[1]) {
                let pair = (kind.clone(), role);
                if !found.contains_key(&pair) {
                    failures.push(format!(
                        "Contract differences row `{}` `{}`: Solite and Sowel agree (stale row)",
                        pair.0, pair.1
                    ));
                }
                listed.insert(pair);
            }
        }
    }
    for ((kind, role), what) in &found {
        if !listed.contains(&(kind.clone(), role.clone())) {
            failures.push(format!(
                "contract {kind}.{role}: {what}, and no row in Contract differences"
            ));
        }
    }
    failures
}

/// The failures of one subset table against the code's list.
fn check_table(
    heading: &str,
    rows: Option<&Vec<Vec<String>>>,
    code: &BTreeSet<String>,
) -> Vec<String> {
    let Some(rows) = rows else {
        return vec![format!(
            "docs/sowel-subset.md: no table under `## {heading}`"
        )];
    };
    let table: BTreeSet<String> = rows.iter().filter_map(|r| r.first().cloned()).collect();
    let mut failures = Vec::new();
    for missing in code.difference(&table) {
        failures.push(format!(
            "docs/sowel-subset.md, {heading}: `{missing}` is in the code, not in the table"
        ));
    }
    for extra in table.difference(code) {
        failures.push(format!(
            "docs/sowel-subset.md, {heading}: `{extra}` is in the table, not in the code"
        ));
    }
    failures
}

/// The subset tables against the code.
fn check_subset(doc: &str) -> Vec<String> {
    let tables = tables(doc);
    let routes: BTreeSet<String> = ROUTES
        .iter()
        .chain(solite_core::portal::ROUTES)
        .map(|(method, path)| format!("{method} {path}"))
        .collect();
    let behaviour: BTreeSet<String> = EquipmentType::ALL
        .into_iter()
        .filter(|t| rules::has_rules(*t))
        .map(|t| t.as_str().to_string())
        .collect();
    let events: BTreeSet<String> = EngineEvent::NAMES.iter().map(|e| e.to_string()).collect();
    let keys: BTreeSet<String> = settings::KEYS.iter().map(|k| k.to_string()).collect();
    let mut failures = Vec::new();
    for (heading, code) in [
        ("Data categories", data_categories()),
        ("Order categories", order_categories()),
        ("Events", events),
        ("Settings keys", keys),
        ("Routes", routes),
        ("Equipment types with behaviour", behaviour),
    ] {
        failures.extend(check_table(heading, tables.get(heading), &code));
    }
    failures
}

/// Everything that fails Solite against one snapshot.
fn check_all(sowel: &Snapshot) -> Vec<String> {
    let doc = subset_doc();
    let left_out = tables(&doc).remove("Left out").unwrap_or_default();
    let union = |name: &str| sowel.unions.get(name).cloned().unwrap_or_default();
    let types: BTreeSet<String> = EquipmentType::ALL
        .iter()
        .map(|t| t.as_str().to_string())
        .collect();
    let sowel_types = union("EquipmentType");
    let mut failures = check_left_out(
        "union EquipmentType",
        "EquipmentType: Sowel's",
        &sowel_types,
        &types,
        &left_out,
    );
    for extra in types.difference(&sowel_types) {
        failures.push(format!("EquipmentType: `{extra}` is not Sowel's"));
    }
    let sowel_equipment = sowel
        .interfaces
        .get("Equipment")
        .cloned()
        .unwrap_or_default();
    failures.extend(check_left_out(
        "field",
        "Equipment: Sowel's field",
        &sowel_equipment,
        &solite_equipment_keys(),
        &left_out,
    ));
    for row in &left_out {
        if !matches!(
            row.first().map(String::as_str),
            Some("union EquipmentType" | "field")
        ) {
            failures.push(format!("Left out row {row:?}: an unknown kind"));
        }
    }
    let decisions = fs::read_to_string(root().join("docs/decisions.md")).expect("decisions");
    let former = former_names(&doc);
    // A former name is checked by its own table, not by Deviations.
    let names = solite_names();
    let others: Vec<Name> = names
        .iter()
        .filter(|n| !former.iter().any(|f| f.kind == n.kind && f.name == n.name))
        .cloned()
        .collect();
    failures.extend(check_names(&others, sowel, &deviations(&doc), &decisions));
    failures.extend(check_former(&names, sowel, &former));
    failures.extend(check_meaning(
        sowel,
        &catalog_data(),
        &catalog_orders(),
        &doc,
    ));
    failures.extend(check_contracts(sowel, &doc));
    failures.extend(check_subset(&doc));
    failures
}

// ---------------------------------------------------------------- the tests

#[test]
fn solite_is_a_subset_of_sowel() {
    let snapshot_file = snapshot_path();
    let repo = sowel_repo().unwrap_or_else(|e| panic!("sowel contract: {e}"));
    let strict = std::env::var("SOWEL_STRICT").as_deref() == Ok("1");
    assert!(
        !strict || repo.is_some(),
        "sowel contract: SOWEL_STRICT needs the Sowel repository (SOWEL_REPO)"
    );
    if std::env::var("SOWEL_SNAPSHOT").as_deref() == Ok("write") {
        let repo = repo
            .as_ref()
            .expect("SOWEL_SNAPSHOT=write needs the Sowel repository");
        let snapshot = extract(repo).unwrap_or_else(|e| panic!("sowel contract: {e}"));
        let text = serde_json::to_string_pretty(&snapshot).expect("serialised") + "\n";
        fs::write(&snapshot_file, text).expect("snapshot written");
        println!("sowel contract: snapshot written from {}", repo.display());
    }
    let snapshot: Snapshot = serde_json::from_str(
        &fs::read_to_string(&snapshot_file)
            .unwrap_or_else(|e| panic!("sowel contract: {}: {e}", snapshot_file.display())),
    )
    .expect("a snapshot");
    let mut failures = check_all(&snapshot);
    let older = repo
        .as_deref()
        .and_then(|repo| older_clone(repo, &snapshot.commit))
        .unwrap_or_default();
    let against = match repo {
        None => format!(
            "../sowel not found, checked against the snapshot only ({})",
            snapshot.commit
        ),
        Some(repo) => {
            let live = extract(&repo).unwrap_or_else(|e| panic!("sowel contract: {e}"));
            let drift = differences(&snapshot, &live);
            failures.extend(drift_failures(strict, &drift));
            if !strict && !drift.is_empty() {
                println!(
                    "sowel contract: warning, the snapshot ({}) differs from {} ({}); rewrite it with SOWEL_SNAPSHOT=write cargo test -p solite-core --features script-recipes --test sowel_contract:",
                    snapshot.commit,
                    repo.display(),
                    live.commit
                );
                for line in &drift {
                    println!("  {line}");
                }
            }
            for failure in check_all(&live) {
                let line = format!("{failure} (against {})", repo.display());
                if !failures.contains(&failure) {
                    failures.push(line);
                }
            }
            format!(
                "checked against the snapshot ({}) and {} ({})",
                snapshot.commit,
                repo.display(),
                live.commit
            )
        }
    };
    if !failures.is_empty() {
        panic!(
            "sowel contract: {older}{} deviation(s):\n  {}\nTo fix: {REFRESH}",
            failures.len(),
            failures.join("\n  ")
        );
    }
    println!("sowel contract: OK ({against})");
}

const SAMPLE: &str = r#"
// A comment with "quotes" and a union: export type Nope = "x";
export type Kind =
  | "one" // trailing
  /* block "comment" */
  | "two"
  | (string & {});

export interface Base {
  id: string;
}

export interface Thing extends Base {
  /** A doc comment: with a colon. */
  name?: string;
  nested: { inner: number; other: string };
  list: Array<{ deep: string }>;
  kind: "a" | "b";
  readonly fixed: number;
}

export type EngineEvent =
  | { type: "x.created"; thing: Thing }
  | {
      type: "x.removed";
      id: string;
    };

export function register(app: App) {
  app.get("/api/v1/things", async () => []);
  app.post<{
    Params: { id: string };
    Body: { name: string };
  }>(
    "/api/v1/things/:id/rename",
    async () => ({}),
  );
}
"#;

#[test]
fn the_extractor_reads_unions_interfaces_events_and_routes() {
    let text = strip_comments(SAMPLE);
    assert_eq!(
        union_values(&text, "Kind").unwrap(),
        ["one", "two"].iter().map(|s| s.to_string()).collect()
    );
    assert_eq!(
        interface_fields(&text, "Thing").unwrap(),
        ["id", "name", "nested", "list", "kind", "fixed"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    );
    assert_eq!(
        field_literals(&text, "Thing", "kind").unwrap(),
        ["a", "b"].iter().map(|s| s.to_string()).collect()
    );
    assert_eq!(
        engine_events(&text).unwrap(),
        ["x.created", "x.removed"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    );
    assert_eq!(
        routes_of(&text),
        ["GET /api/v1/things", "POST /api/v1/things/:/rename"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    );
}

#[test]
fn translation_keys_are_not_settings_keys() {
    let text = r#"const a = s["home.name"]; t("home.welcome"); t(
  "home.noZones"); const k = "home.";"#;
    assert_eq!(
        settings_keys(text),
        ["home.name".to_string()].into_iter().collect()
    );
}

#[test]
fn a_name_the_extractor_cannot_find_fails_naming_it() {
    let text = strip_comments(SAMPLE);
    assert_eq!(
        union_values(&text, "Nope").unwrap_err(),
        "union Nope not found"
    );
    assert_eq!(
        interface_fields(&text, "Missing").unwrap_err(),
        "interface Missing not found"
    );
}

#[test]
fn sowel_repo_pointing_at_a_folder_without_types_fails_naming_the_file() {
    let error = checked_repo(std::env::temp_dir().join("solite-not-sowel")).unwrap_err();
    assert!(
        error.contains("solite-not-sowel has no src/shared/types.ts"),
        "{error}"
    );
}

fn tiny_sowel() -> Snapshot {
    Snapshot {
        commit: "test".into(),
        unions: BTreeMap::new(),
        interfaces: BTreeMap::new(),
        slot_types: BTreeSet::new(),
        events: ["device.discovered".to_string()].into_iter().collect(),
        settings: BTreeSet::new(),
        routes: ["GET /api/v1/zones".to_string()].into_iter().collect(),
        data_meanings: BTreeMap::new(),
        order_meanings: BTreeMap::new(),
        contracts: BTreeMap::new(),
    }
}

#[test]
fn a_name_outside_sowel_and_not_a_deviation_fails() {
    let solite = vec![
        name("event", "device.discovered"),
        name("event", "device.renamed"),
    ];
    let failures = check_names(&solite, &tiny_sowel(), &[], "");
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("device.renamed"), "{failures:?}");
}

#[test]
fn a_listed_deviation_passes_and_a_stale_row_fails() {
    let solite = vec![name("route", "GET /api/v1/settings/timezones")];
    let listed = |name: &str, decision: &str| Deviation {
        kind: "route".into(),
        name: name.into(),
        decision: decision.into(),
    };
    let decisions = "## D41: time zones\n";
    assert!(
        check_names(
            &solite,
            &tiny_sowel(),
            &[listed("GET /api/v1/settings/timezones", "D41")],
            decisions
        )
        .is_empty()
    );
    // A row Solite no longer has.
    let failures = check_names(
        &solite,
        &tiny_sowel(),
        &[
            listed("GET /api/v1/settings/timezones", "D41"),
            listed("GET /api/v1/gone", "D41"),
        ],
        decisions,
    );
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("gone"), "{failures:?}");
    // A row Sowel now has.
    let solite = vec![name("route", "GET /api/v1/zones")];
    let failures = check_names(
        &solite,
        &tiny_sowel(),
        &[listed("GET /api/v1/zones", "D41")],
        decisions,
    );
    assert!(failures[0].contains("Sowel has it"), "{failures:?}");
    // A decision that does not exist.
    let solite = vec![name("route", "GET /api/v1/settings/timezones")];
    let failures = check_names(
        &solite,
        &tiny_sowel(),
        &[listed("GET /api/v1/settings/timezones", "D99")],
        decisions,
    );
    assert!(failures[0].contains("D99"), "{failures:?}");
}

#[test]
fn a_subset_table_that_differs_from_the_code_fails() {
    let code: BTreeSet<String> = ["a", "b"].iter().map(|s| s.to_string()).collect();
    let rows = vec![vec!["a".to_string()], vec!["c".to_string()]];
    let failures = check_table("Events", Some(&rows), &code);
    assert_eq!(failures.len(), 2, "{failures:?}");
    assert!(failures.iter().any(|f| f.contains("`b` is in the code")));
    assert!(failures.iter().any(|f| f.contains("`c` is in the table")));
    assert_eq!(check_table("Events", None, &code).len(), 1);
}

#[test]
fn an_equipment_type_missing_from_solite_fails() {
    let mut sowel = tiny_sowel();
    let mut types: BTreeSet<String> = EquipmentType::ALL
        .iter()
        .map(|t| t.as_str().to_string())
        .collect();
    types.insert("teleporter".into());
    sowel.unions.insert("EquipmentType".into(), types);
    let failures = check_all(&sowel);
    assert!(
        failures
            .iter()
            .any(|f| f == "EquipmentType: Sowel's `teleporter` missing in Solite"),
        "{failures:?}"
    );
}

#[test]
fn the_equipment_with_every_optional_field_keeps_them_all() {
    let keys = solite_equipment_keys();
    for field in [
        "energyProfile",
        "requireConfirmation",
        "trackOrderOutcome",
        "meteringParentId",
        "separateSupply",
        "localProduction",
        "family",
        "plugInHybrid",
        "usualVehicleId",
        "solarProfile",
        "invertDirection",
        "timedCommand",
    ] {
        assert!(keys.contains(field), "{field} lost: {keys:?}");
    }
}

#[test]
fn the_subset_doc_names_the_virtual_bindings_and_their_two_categories() {
    let doc = fs::read_to_string(root().join("docs/sowel-subset.md")).expect("the subset doc");
    let section = doc
        .split("### Virtual data bindings")
        .nth(1)
        .expect("a section on the virtual data bindings");
    let section = section.split("\n## ").next().expect("a section");
    for category in VIRTUAL_CATEGORIES {
        assert!(
            section.contains(category),
            "{category} is named in the section"
        );
    }
    assert!(section.contains("`enum`") && section.contains("empty"));
}

#[test]
fn the_metering_data_have_the_names_types_categories_and_units_of_sowels_plugin() {
    // Spec 090 (R6). The literals are copied from Sowel's Zigbee2MQTT plugin at `f2c78fa`
    // (`src/energy-counter.ts`, `src/z2m-parser.ts`): `energy` is the Wh since the previous
    // report, `energy_total` the counter, `voltage` in V (category `voltage`), `power_factor`
    // without an entry of `PROPERTY_TO_CATEGORY` (so `generic`). Nothing reads the plugin here;
    // the one real check against Sowel is that each category is in the snapshot's `DataCategory`.
    let plugin = [
        ("power", ValueType::Number, "power", Some("W")),
        ("energy", ValueType::Number, "energy", Some("Wh")),
        ("energy_total", ValueType::Number, "generic", Some("kWh")),
        ("current", ValueType::Number, "current", Some("A")),
        ("voltage", ValueType::Number, "voltage", Some("V")),
        ("power_factor", ValueType::Number, "generic", None),
    ];
    let mut specs: Vec<&catalog::DataSpec> = Vec::new();
    for cluster in [0x0702, 0x0B04] {
        specs.extend(catalog::data_for_cluster(cluster));
    }
    let readings: Vec<catalog::DataSpec> = ["mains_voltage", "power_factor"]
        .iter()
        .map(|kind| catalog::data_for_reading(kind).expect("a first-reading data"))
        .collect();
    specs.extend(readings.iter());
    for (key, value_type, category, unit) in plugin {
        let spec = specs
            .iter()
            .find(|s| s.key == key)
            .unwrap_or_else(|| panic!("no data `{key}` in the catalog"));
        assert_eq!(
            (spec.value_type, spec.category, spec.unit),
            (value_type, category, unit),
            "{key}"
        );
    }
    let snapshot: Snapshot =
        serde_json::from_str(&fs::read_to_string(snapshot_path()).expect("the snapshot file"))
            .expect("a snapshot");
    let categories = snapshot.unions.get("DataCategory").expect("DataCategory");
    for spec in &specs {
        assert!(
            categories.contains(spec.category),
            "`{}`: category `{}` is not in Sowel's DataCategory",
            spec.key,
            spec.category
        );
    }
}

fn snapshot() -> Snapshot {
    serde_json::from_str(&fs::read_to_string(snapshot_path()).expect("the snapshot file"))
        .expect("a snapshot")
}

#[test]
fn the_category_table_is_read_with_its_constants_and_spreads() {
    let text = strip_comments(
        r#"
const CELSIUS = { types: ["number"], unit: "°C", accepts: ["C"] } as const;
const ANY: readonly DataType[] = [];
export const DATA_CATEGORIES: Readonly<Record<DataCategory, Rule>> = {
  // a comment, with { braces }
  temperature: { ...CELSIUS, meaning: "Inside a room: \"only\", { nothing } else." },
  motion: { types: ["boolean"], whenTrue: "someone is there", meaning: "Motion." },
  energy: { types: ["number"], unit: "Wh", counts: "increment", values: SOMETHING },
  generic: {
    types: ANY,
    tolerant: true,
  },
};
"#,
    );
    let read = meanings(&text, "DATA_CATEGORIES").expect("read");
    assert_eq!(read.len(), 4);
    assert_eq!(read["temperature"].types, ["number"]);
    assert_eq!(read["temperature"].unit.as_deref(), Some("°C"));
    assert!(read["temperature"].accepts.contains("C"));
    assert_eq!(
        read["motion"].when_true.as_deref(),
        Some("someone is there")
    );
    assert_eq!(read["energy"].counts.as_deref(), Some("increment"));
    assert!(read["generic"].types.is_empty());
    assert_eq!(
        meanings(&text, "ORDER_CATEGORIES").unwrap_err(),
        "const ORDER_CATEGORIES not found"
    );
}

/// The catalogue with one data changed, against the snapshot.
fn with_data(key: &str, change: impl Fn(&mut DataSpec)) -> Vec<String> {
    let mut data = catalog_data();
    data.iter_mut().filter(|d| d.key == key).for_each(change);
    check_meaning(&snapshot(), &data, &catalog_orders(), &subset_doc())
}

#[test]
fn a_unit_or_a_type_that_is_not_the_tables_fails() {
    for (key, unit) in [
        ("temperature", Some("°F")),
        ("temperature", None),
        ("humidity", Some("g/m³")),
        ("energy", Some("kWh")),
        ("energy_total", Some("Wh")),
        ("battery_low", Some("%")),
    ] {
        let failures = with_data(key, |d| d.unit = unit);
        assert!(
            failures
                .iter()
                .any(|f| f.contains(&format!("data `{key}`"))),
            "{key} {unit:?}: {failures:?}"
        );
    }
    for key in ["temperature", "contact", "tamper"] {
        let failures = with_data(key, |d| d.value_type = ValueType::Text);
        assert!(
            failures
                .iter()
                .any(|f| f.contains(&format!("data `{key}`"))),
            "{key}: {failures:?}"
        );
    }
    let mut orders = catalog_orders();
    orders[0].value_type = ValueType::Json;
    let failures = check_meaning(&snapshot(), &catalog_data(), &orders, &subset_doc());
    assert!(
        failures.iter().any(|f| f.contains("type json")),
        "{failures:?}"
    );
}

#[test]
fn a_direction_sowel_changes_fails() {
    let mut sowel = snapshot();
    if let Some(m) = sowel.data_meanings.get_mut("contact_door") {
        m.when_true = Some("open".into());
    }
    if let Some(m) = sowel.data_meanings.get_mut("energy") {
        m.counts = Some("total".into());
    }
    let failures = check_meaning(&sowel, &catalog_data(), &catalog_orders(), &subset_doc());
    assert_eq!(failures.len(), 2, "{failures:?}");
}

#[test]
fn a_meaning_deviation_that_no_longer_differs_is_stale() {
    let failures = with_data("voltage", |d| d.unit = Some("V"));
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("stale row"), "{failures:?}");
}

#[test]
fn a_type_left_out_is_accepted_only_when_listed_with_its_reason() {
    let set =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(|s| s.to_string()).collect() };
    let row = |name: &str, reason: &str| {
        vec![
            "union EquipmentType".to_string(),
            name.to_string(),
            reason.to_string(),
        ]
    };
    let run = |rows: &[Vec<String>]| {
        check_left_out(
            "union EquipmentType",
            "type",
            &set(&["a", "window"]),
            &set(&["a"]),
            rows,
        )
    };
    assert!(run(&[row("window", "no device")]).is_empty());
    assert_eq!(run(&[]).len(), 1);
    assert_eq!(run(&[row("window", "")]).len(), 1);
    // A row for a type Solite has, and one Sowel does not have.
    assert_eq!(
        run(&[row("window", "x"), row("a", "x"), row("gone", "x")]).len(),
        2
    );
}

#[test]
fn a_difference_with_sowel_fails_in_strict_mode_only_and_names_itself() {
    let old = snapshot();
    let mut new = old.clone();
    new.unions
        .entry("DataCategory".into())
        .or_default()
        .insert("teleport_distance".into());
    if let Some(m) = new.data_meanings.get_mut("pressure") {
        m.unit = Some("Pa".into());
    }
    let drift = differences(&old, &new);
    assert!(drift_failures(false, &drift).is_empty());
    let failures = drift_failures(true, &drift);
    assert_eq!(failures.len(), 2, "{failures:?}");
    assert!(failures[0].contains("+ teleport_distance"), "{failures:?}");
    assert!(
        failures[1].contains("data category pressure"),
        "{failures:?}"
    );
    assert!(drift_failures(true, &differences(&old, &old)).is_empty());
}

/// A few contracts written as Sowel writes them.
const CONTRACT_SAMPLE: &str = r#"
const role = (name: string, data: readonly DataCategory[] | null) => ({ role: name });
const ON_OFF = role("state", ["on_off_state"], ["toggle_power"], "required");
const METERING = [reading("power", "power"), reading("energy", "energy")];
const OWN_USE = METERING.map((r): ContractRole => ({ ...r, ownUse: true }));
const METER: EquipmentContract = {
  roles: [reading("power", "power")],
  offeredFor: ["energy"],
};
export const EQUIPMENT_CONTRACTS: Readonly<Record<EquipmentType, EquipmentContract>> = {
  switch: { roles: [ON_OFF, ...METERING] },
  thermostat: {
    roles: [always("power", null, ["toggle_power"]), reading("power", "power")],
    extras: "all",
  },
  energy_meter: METER,
  main_energy_meter: { ...METER, offeredFor: ["energy"] },
  vmc: { roles: [...OWN_USE.filter((r) => r.role !== "power")] },
  pool_pump: { roles: [ON_OFF, ...OWN_USE] },
};
"#;

#[test]
fn the_contracts_are_read_with_their_calls_constants_and_spreads() {
    let read = contracts(CONTRACT_SAMPLE).unwrap();
    let set =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(|n| n.to_string()).collect() };
    let points = |data: &[&str], orders: &[&str]| Points {
        data: set(data),
        orders: set(orders),
    };
    assert_eq!(
        read["switch"]["state"],
        points(&["on_off_state"], &["toggle_power"])
    );
    assert_eq!(read["switch"]["energy"], points(&["energy"], &[]));
    // One alias for an order and a reading.
    assert_eq!(
        read["thermostat"]["power"],
        points(&["power"], &["toggle_power"])
    );
    assert_eq!(read["main_energy_meter"], read["energy_meter"]);
    assert_eq!(read["vmc"].keys().collect::<Vec<_>>(), ["energy"]);
    assert_eq!(read["pool_pump"], read["switch"]);
    assert_eq!(read.len(), 6);
    // What a list of roles becomes in a way not known here is refused.
    let renamed =
        CONTRACT_SAMPLE.replace("({ ...r, ownUse: true })", "({ ...r, role: r.role + 1 })");
    assert!(contracts(&renamed).unwrap_err().contains("METERING.map"));
    let lost = CONTRACT_SAMPLE.replace("...METERING", "...METERS");
    assert!(contracts(&lost).unwrap_err().contains("METERS"));
}

#[test]
fn a_contract_that_differs_from_sowels_fails_unless_its_row_says_why() {
    let sowel = snapshot();
    let doc = subset_doc();
    assert_eq!(check_contracts(&sowel, &doc), Vec::<String>::new());

    // Sowel's switch no longer takes the on/off order: named, with the role.
    let mut moved = sowel.clone();
    let state = moved
        .contracts
        .get_mut("switch")
        .and_then(|roles| roles.get_mut("state"))
        .expect("Sowel's switch has a state");
    state.orders.clear();
    let failures = check_contracts(&moved, &doc);
    assert!(
        failures.len() == 1 && failures[0].starts_with("contract switch.state:"),
        "{failures:?}"
    );

    // And the other way: Sowel's role reads or accepts more than Solite's of the same name.
    for orders in [false, true] {
        let mut wider = sowel.clone();
        let state = wider
            .contracts
            .get_mut("switch")
            .and_then(|roles| roles.get_mut("state"))
            .expect("Sowel's switch has a state");
        let points = if orders {
            &mut state.orders
        } else {
            &mut state.data
        };
        points.insert("made_up".into());
        let failures = check_contracts(&wider, &doc);
        assert!(
            failures.len() == 1 && failures[0].starts_with("contract switch.state:"),
            "{failures:?}"
        );
    }

    // A role Sowel adds is told too.
    let mut richer = sowel.clone();
    richer
        .contracts
        .get_mut("sensor")
        .expect("a sensor")
        .insert("radon".into(), Points::default());
    let failures = check_contracts(&richer, &doc);
    assert!(
        failures.len() == 1 && failures[0].contains("sensor.radon: missing in Solite"),
        "{failures:?}"
    );

    // A row that says a difference there is none is stale; a row without a reason counts for nothing.
    let stale = doc.replace("| `door` | `state` |", "| `door`, `switch` | `state` |");
    let failures = check_contracts(&sowel, &stale);
    assert!(
        failures
            .iter()
            .any(|f| f.contains("row `switch` `state`: Solite and Sowel agree")),
        "{failures:?}"
    );
    let row = doc
        .lines()
        .find(|line| line.starts_with("| `gate` | `state` |"))
        .expect("the row of a gate's state");
    let silent = doc.replace(row, "| `gate` | `state` | |");
    let failures = check_contracts(&sowel, &silent);
    assert!(
        failures.iter().any(|f| f.contains("no reason")),
        "{failures:?}"
    );
    assert!(
        failures
            .iter()
            .any(|f| f.starts_with("contract gate.state:")),
        "{failures:?}"
    );

    // A Sowel without contracts has nothing to compare.
    let mut older = sowel;
    older.contracts.clear();
    assert!(check_contracts(&older, &doc).is_empty());
}
