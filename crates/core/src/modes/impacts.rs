//! What a mode does in a zone when it turns on (spec 071): Sowel's `ZoneModeImpact` and
//! `ZoneModeImpactAction` (`src/shared/types.ts`), one impact per (mode, zone) pair. They are kept in
//! `mode-impacts.json` and never held in RAM between requests (the worst case has no room for
//! them): the home reads the file when a route or an activation needs it, so this module is pure
//! data and rules, with no I/O.

use std::io::{self, Write};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::devices::Id;
use crate::failure::{Failure, Outcome};

/// Impacts kept in all (a new pair past it is 409). The file's cap below is the real limit: a
/// typical impact (two or three actions of short values) is about 250 bytes.
pub const MAX_IMPACTS: usize = 32;
/// Actions of one impact (more is 400).
pub const MAX_IMPACT_ACTIONS: usize = 8;
/// An order's `value` and a `params` object, in bytes of JSON each (more is 400).
pub const MAX_ACTION_VALUE_BYTES: usize = 256;
/// The file, in bytes, checked by size before it is read (spec 066's way); a change whose new
/// file would pass it is 409. It bounds the transient RAM of a read: the text, its parsed form and
/// the answer, about 3 times this in PSRAM for the time of one request.
pub const MAX_IMPACTS_FILE_BYTES: usize = 8 * 1024;
/// The body of `PUT /modes/:id/impacts/:zoneId`, in bytes: an impact larger than the file could
/// never be kept, so a larger body is refused before it is parsed.
pub const MAX_IMPACT_BODY_BYTES: usize = MAX_IMPACTS_FILE_BYTES;

/// The kinds of action (Sowel's `type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Order,
    RecipeToggle,
    RecipeParams,
}

/// Sowel's `ZoneModeImpactAction`. One flat record (a `RawValue` cannot sit in a tagged enum):
/// `validate` keeps only the fields of its kind, so what is stored has Sowel's three shapes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    #[serde(rename = "type")]
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_alias: Option<String>,
    /// An order's value, kept as the JSON text received (never parsed value, which takes far more
    /// memory); absent when the body gave none or `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Box<RawValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// A recipe's params to replace, a JSON object as text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Box<RawValue>>,
}

fn bad(what: &str) -> Failure {
    Failure::new(400, format!("Invalid action: {what}"))
}

fn text(field: Option<String>, name: &str) -> Outcome<String> {
    match field {
        Some(text) if !text.is_empty() => Ok(text),
        _ => Err(bad(&format!("{name} is required"))),
    }
}

impl Action {
    /// The action as Sowel's shape of its kind, or 400: the fields of its kind present and of the
    /// right type, an order's `value` and the `params` at most `MAX_ACTION_VALUE_BYTES` of JSON,
    /// `params` an object. The fields of the other kinds are dropped.
    pub fn validate(self) -> Outcome<Action> {
        let nothing = Action {
            kind: self.kind,
            equipment_id: None,
            order_alias: None,
            value: None,
            instance_id: None,
            enabled: None,
            params: None,
        };
        match self.kind {
            Kind::Order => {
                if let Some(value) = &self.value
                    && value.get().len() > MAX_ACTION_VALUE_BYTES
                {
                    return Err(bad(&format!(
                        "value longer than {MAX_ACTION_VALUE_BYTES} bytes"
                    )));
                }
                Ok(Action {
                    equipment_id: Some(text(self.equipment_id, "equipmentId")?),
                    order_alias: Some(text(self.order_alias, "orderAlias")?),
                    value: self.value,
                    ..nothing
                })
            }
            Kind::RecipeToggle => Ok(Action {
                instance_id: Some(text(self.instance_id, "instanceId")?),
                enabled: Some(self.enabled.ok_or_else(|| bad("enabled is required"))?),
                ..nothing
            }),
            Kind::RecipeParams => {
                let params = self.params.ok_or_else(|| bad("params is required"))?;
                if params.get().len() > MAX_ACTION_VALUE_BYTES {
                    return Err(bad(&format!(
                        "params longer than {MAX_ACTION_VALUE_BYTES} bytes"
                    )));
                }
                if !params.get().starts_with('{') {
                    return Err(bad("params must be an object"));
                }
                Ok(Action {
                    instance_id: Some(text(self.instance_id, "instanceId")?),
                    params: Some(params),
                    ..nothing
                })
            }
        }
    }
}

/// Sowel's `ZoneModeImpact`. Its actions stay the JSON text they were written as (one string,
/// never a parsed tree of `Action`s, which takes about twice the text): the routes that list
/// impacts pass the text through, and only the impact that runs, or is set, is parsed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneModeImpact {
    pub id: Id,
    pub mode_id: Id,
    pub zone_id: Id,
    pub actions: Box<RawValue>,
}

impl ZoneModeImpact {
    /// The actions, parsed for the time of a run; none for text that is not a list of actions
    /// (a file written by hand).
    pub fn parsed_actions(&self) -> Result<Vec<Action>, String> {
        serde_json::from_str(self.actions.get()).map_err(|e| e.to_string())
    }
}

/// The actions of a `PUT` body `{actions}`, validated: 400 when the body is not that, an action
/// is malformed or there are more than `MAX_IMPACT_ACTIONS`.
pub fn parse_body(body: &[u8]) -> Outcome<Vec<Action>> {
    #[derive(Deserialize)]
    struct Body {
        actions: Vec<Action>,
    }
    if body.len() > MAX_IMPACT_BODY_BYTES {
        return Err(Failure::new(400, "Body too large for an impact"));
    }
    let parsed: Body = serde_json::from_slice(body)
        .map_err(|_| Failure::new(400, "Invalid body: actions must be an array of actions"))?;
    if parsed.actions.len() > MAX_IMPACT_ACTIONS {
        return Err(Failure::new(
            400,
            format!("Too many actions ({MAX_IMPACT_ACTIONS})"),
        ));
    }
    parsed.actions.into_iter().map(Action::validate).collect()
}

/// The impacts read from the text of `mode-impacts.json`; at most `MAX_IMPACTS` are kept.
pub fn parse_file(text: &str) -> Result<Vec<ZoneModeImpact>, String> {
    let mut list: Vec<ZoneModeImpact> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    list.truncate(MAX_IMPACTS);
    Ok(list)
}

/// Counts what is written to it.
struct Counter(usize);

impl Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The size of the file these impacts make, counted without building its text.
pub fn file_size(list: &[ZoneModeImpact]) -> usize {
    let mut counter = Counter(0);
    // Writing to a counter cannot fail; a failure would only count short.
    let _ = serde_json::to_writer(&mut counter, list);
    counter.0
}

/// The file as chunks, one impact each (never the whole text at once): `next` gives `[`, then each
/// impact (a comma before all but the first), then `]`, then `None`.
pub fn chunks(list: &[ZoneModeImpact]) -> impl FnMut() -> io::Result<Option<String>> + '_ {
    let mut step = 0usize;
    move || {
        let at = step;
        step += 1;
        match at {
            0 => Ok(Some("[".to_string())),
            n if n <= list.len() => {
                let json = serde_json::to_string(&list[n - 1]).map_err(io::Error::other)?;
                Ok(Some(if n > 1 { format!(",{json}") } else { json }))
            }
            n if n == list.len() + 1 => Ok(Some("]".to_string())),
            _ => Ok(None),
        }
    }
}

/// Sets the impact of a pair: replaces its actions keeping its id, or adds it with `new_id`.
/// 409 `Mode impacts are full` for a new pair past `MAX_IMPACTS` and when the file would pass
/// `MAX_IMPACTS_FILE_BYTES`; the list is then left as it was.
pub fn upsert(
    list: &mut Vec<ZoneModeImpact>,
    mode: Id,
    zone: Id,
    actions: &[Action],
    new_id: impl FnOnce() -> Outcome<Id>,
) -> Outcome<ZoneModeImpact> {
    let full = || Failure::new(409, "Mode impacts are full");
    let actions = serde_json::value::to_raw_value(actions)
        .map_err(|_| Failure::new(500, "Internal error"))?;
    let at = list
        .iter()
        .position(|i| i.mode_id == mode && i.zone_id == zone);
    let previous = at.map(|at| list[at].clone());
    let impact = match &previous {
        Some(old) => ZoneModeImpact {
            actions,
            ..old.clone()
        },
        None => {
            if list.len() >= MAX_IMPACTS {
                return Err(full());
            }
            ZoneModeImpact {
                id: new_id()?,
                mode_id: mode,
                zone_id: zone,
                actions,
            }
        }
    };
    match at {
        Some(at) => list[at] = impact.clone(),
        None => list.push(impact.clone()),
    }
    if file_size(list) > MAX_IMPACTS_FILE_BYTES {
        match (at, previous) {
            (Some(at), Some(old)) => list[at] = old,
            _ => {
                list.pop();
            }
        }
        return Err(full());
    }
    Ok(impact)
}
