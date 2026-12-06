//! The dashboard's widgets (spec 075): Sowel's `DashboardWidget`, `WidgetConfig` and `WidgetFamily`
//! (`src/shared/types.ts:2448-2491`) and the rules of `src/api/routes/dashboard.ts`. The widgets
//! are kept in `dashboard-widgets.json` and never held in RAM between requests (D98, as the mode
//! impacts): the home reads the file when a route needs it, so this module is pure data and rules,
//! with no I/O. Sowel's `recipe` widget is a valid body (answered 400, no recipe of the box
//! declares a tile) and is never stored, so `Widget` has no `recipeInstanceId`.

use std::io::{self, Write};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::devices::{Id, iso};
use crate::equipments::MAX_ALIAS_CHARS;
use crate::failure::{Failure, Outcome};

/// Widgets kept in all (one more is 409). The file's cap below is the real limit: a widget is
/// about 200 bytes. 16 and 4 KiB, not the 32 and 8 KiB first written: with the file at 8 KiB the
/// worst case of memory (`tests/memory_worst_case.rs`) passed the 1 MiB ceiling, which is not
/// raised (spec 075 R1).
pub const MAX_WIDGETS: usize = 16;
/// The file, in bytes, checked by size before it is read (spec 066's way); a change whose new
/// file would pass it is 409. It bounds the transient RAM of a read: the text, its parsed form
/// (several times the text, each widget holds its strings) and the answer, for the time of one
/// request. It is also the longest body of a write.
pub const MAX_WIDGETS_FILE_BYTES: usize = 4 * 1024;
/// A label, in characters (more is 400).
pub const MAX_LABEL_CHARS: usize = 64;
/// An icon key, in characters (more is 400).
pub const MAX_ICON_CHARS: usize = 32;
/// The sensor values a widget shows (more is 400).
pub const MAX_VISIBLE_BINDINGS: usize = 8;
/// One of them, in characters after trimming: the alias bound (`api::input::alias` counts so).
pub const MAX_BINDING_ALIAS_CHARS: usize = MAX_ALIAS_CHARS;

/// The kinds of widget kept (Sowel's `recipe` is never stored).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Equipment,
    Zone,
}

/// Sowel's `WidgetFamily` cut to the four the box serves (its route accepts the same four).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Lights,
    Shutters,
    Heating,
    Sensors,
}

impl Family {
    fn parse(text: &str) -> Option<Family> {
        match text {
            "lights" => Some(Family::Lights),
            "shutters" => Some(Family::Shutters),
            "heating" => Some(Family::Heating),
            "sensors" => Some(Family::Sensors),
            _ => None,
        }
    }
}

/// Sowel's `WidgetConfig`; other keys are dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_bindings: Option<Vec<String>>,
    /// Kept as given (the box has no timed command).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed: Option<bool>,
}

/// Sowel's `rowToWidget` omits an empty label or icon.
fn blank(text: &Option<String>) -> bool {
    text.as_deref().is_none_or(str::is_empty)
}

/// Sowel's `DashboardWidget` (the equipment and zone kinds).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    pub id: Id,
    #[serde(rename = "type")]
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "blank")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "blank")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<WidgetConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<Family>,
    pub display_order: i64,
    #[serde(with = "iso")]
    pub created_at: u64,
}

/// What a `POST` asks the tile to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Equipment(String),
    Zone {
        zone: String,
        family: Family,
    },
    /// Valid in Sowel, refused here once the instance is looked up.
    Recipe(String),
}

/// A `POST` body, checked for its shape and bounds (the existence checks are the home's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWidget {
    pub target: Target,
    pub label: Option<String>,
    pub icon: Option<String>,
    pub config: Option<WidgetConfig>,
}

/// A `PATCH` body: each field absent (`None`, leaves it), `null` (`Some(None)`, clears it) or a
/// value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Patch {
    pub label: Option<Option<String>>,
    pub icon: Option<Option<String>>,
    pub config: Option<Option<WidgetConfig>>,
}

impl Patch {
    pub fn is_empty(&self) -> bool {
        self.label.is_none() && self.icon.is_none() && self.config.is_none()
    }
}

fn bad(message: impl Into<String>) -> Failure {
    Failure::new(400, message)
}

fn invalid(field: &str) -> Failure {
    bad(format!("Invalid field: {field}"))
}

fn full() -> Failure {
    Failure::new(409, "Dashboard is full")
}

fn object(body: &[u8]) -> Outcome<Map<String, Value>> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(fields)) => Ok(fields),
        _ => Err(bad("Invalid JSON")),
    }
}

/// A text field: absent, `null` or a string of at most `max` characters.
fn text(
    fields: &Map<String, Value>,
    field: &str,
    max: usize,
    what: &str,
) -> Outcome<Option<Option<String>>> {
    match fields.get(field) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(Value::String(text)) => {
            if text.chars().count() > max {
                return Err(bad(format!("{what} longer than {max} characters")));
            }
            Ok(Some(Some(text.clone())))
        }
        Some(_) => Err(invalid(field)),
    }
}

/// A non-empty string field (Sowel's `nonEmptyString`), or absent.
fn id_text(fields: &Map<String, Value>, field: &str) -> Outcome<Option<String>> {
    match fields.get(field) {
        None => Ok(None),
        Some(Value::String(text)) if !text.is_empty() => Ok(Some(text.clone())),
        Some(_) => Err(invalid(field)),
    }
}

fn required(value: Option<String>, field: &str) -> Outcome<String> {
    value.ok_or_else(|| bad(format!("Missing field: {field}")))
}

/// A `config` value: `null` is none; an object keeps `visibleBindings` (at most
/// `MAX_VISIBLE_BINDINGS` aliases of at most `MAX_BINDING_ALIAS_CHARS` characters) and `timed`.
fn config(value: &Value) -> Outcome<Option<WidgetConfig>> {
    let fields = match value {
        Value::Null => return Ok(None),
        Value::Object(fields) => fields,
        _ => return Err(invalid("config")),
    };
    let visible_bindings = match fields.get("visibleBindings") {
        None | Some(Value::Null) => None,
        Some(Value::Array(items)) => {
            if items.len() > MAX_VISIBLE_BINDINGS {
                return Err(bad(format!(
                    "Too many visible bindings ({MAX_VISIBLE_BINDINGS})"
                )));
            }
            let mut kept = Vec::with_capacity(items.len());
            for item in items {
                let Value::String(alias) = item else {
                    return Err(invalid("config"));
                };
                let alias = alias.trim();
                if alias.is_empty() || alias.chars().count() > MAX_BINDING_ALIAS_CHARS {
                    return Err(bad("Invalid visible binding"));
                }
                kept.push(alias.to_string());
            }
            Some(kept)
        }
        Some(_) => return Err(invalid("config")),
    };
    let timed = match fields.get("timed") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(timed)) => Some(*timed),
        Some(_) => return Err(invalid("config")),
    };
    Ok(Some(WidgetConfig {
        visible_bindings,
        timed,
    }))
}

/// The body of `POST /dashboard/widgets`: 400 for a body that is no object, a `type` missing or
/// not `equipment`, `zone` or `recipe`, the id the type needs missing (`family` too for a zone), a
/// `family` outside the four, a text past its bound. Unknown fields are ignored, as Sowel's.
pub fn parse_create(body: &[u8]) -> Outcome<NewWidget> {
    let fields = object(body)?;
    let kind = match fields.get("type") {
        None => return Err(bad("Missing field: type")),
        Some(Value::String(kind)) => kind.as_str(),
        Some(_) => return Err(invalid("type")),
    };
    if !matches!(kind, "equipment" | "zone" | "recipe") {
        return Err(invalid("type"));
    }
    let equipment_id = id_text(&fields, "equipmentId")?;
    let zone_id = id_text(&fields, "zoneId")?;
    let recipe_instance_id = id_text(&fields, "recipeInstanceId")?;
    let family = match fields.get("family") {
        None => None,
        Some(Value::String(text)) => Some(Family::parse(text).ok_or_else(|| invalid("family"))?),
        Some(_) => return Err(invalid("family")),
    };
    let label = text(&fields, "label", MAX_LABEL_CHARS, "Label")?.flatten();
    let icon = text(&fields, "icon", MAX_ICON_CHARS, "Icon")?.flatten();
    let config = match fields.get("config") {
        Some(value) => config(value)?,
        None => None,
    };
    let target = match kind {
        "equipment" => Target::Equipment(required(equipment_id, "equipmentId")?),
        "zone" => {
            let zone = required(zone_id, "zoneId")?;
            let family = family.ok_or_else(|| bad("Missing field: family"))?;
            Target::Zone { zone, family }
        }
        _ => Target::Recipe(required(recipe_instance_id, "recipeInstanceId")?),
    };
    Ok(NewWidget {
        target,
        label,
        icon,
        config,
    })
}

/// The body of `PATCH /dashboard/widgets/:id`. No body, a blank one or `null` is no change (Sowel
/// answers the widget unchanged); anything else must be an object.
pub fn parse_patch(body: &[u8]) -> Outcome<Patch> {
    let blank = body.iter().all(u8::is_ascii_whitespace);
    if blank || body.trim_ascii() == b"null" {
        return Ok(Patch::default());
    }
    let fields = object(body)?;
    let config = match fields.get("config") {
        Some(value) => Some(config(value)?),
        None => None,
    };
    Ok(Patch {
        label: text(&fields, "label", MAX_LABEL_CHARS, "Label")?,
        icon: text(&fields, "icon", MAX_ICON_CHARS, "Icon")?,
        config,
    })
}

/// The ids of `PUT /dashboard/widgets/order`'s `{order}`: an array of non-empty strings, at most
/// `MAX_WIDGETS` of them (400).
pub fn parse_order(body: &[u8]) -> Outcome<Vec<String>> {
    let fields = object(body)?;
    let Some(Value::Array(items)) = fields.get("order") else {
        return Err(bad("Invalid field: order"));
    };
    if items.len() > MAX_WIDGETS {
        return Err(bad(format!("Too many ids ({MAX_WIDGETS})")));
    }
    items
        .iter()
        .map(|item| match item {
            Value::String(id) if !id.is_empty() => Ok(id.clone()),
            _ => Err(bad("Invalid field: order")),
        })
        .collect()
}

/// The widgets read from the text of `dashboard-widgets.json`.
pub fn parse_file(text: &str) -> Result<Vec<Widget>, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// Sowel's order: `displayOrder`, then `createdAt` (a tie keeps the file's order).
pub fn sort(list: &mut [Widget]) {
    crate::sort::sort_by_key(list, |w| (w.display_order, w.created_at));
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

/// The size of the file these widgets make, counted without building its text.
pub fn file_size(list: &[Widget]) -> usize {
    let mut counter = Counter(0);
    // Writing to a counter cannot fail; a failure would only count short.
    let _ = serde_json::to_writer(&mut counter, list);
    counter.0
}

/// The file as chunks, one widget each (never the whole text at once): `next` gives `[`, then each
/// widget (a comma before all but the first), then `]`, then `None`.
pub fn chunks(list: &[Widget]) -> impl FnMut() -> io::Result<Option<String>> + '_ {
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

/// Adds a widget after the highest `displayOrder` (0 for the first). 409 `Dashboard is full` for
/// one more and when the file would pass `MAX_WIDGETS_FILE_BYTES`; the list is then left as it was.
pub fn add(list: &mut Vec<Widget>, id: Id, new: NewWidget, created_at: u64) -> Outcome<Widget> {
    if list.len() >= MAX_WIDGETS {
        return Err(full());
    }
    let (kind, equipment_id, zone_id, family) = match new.target {
        Target::Equipment(id) => (Kind::Equipment, Id::parse(&id), None, None),
        Target::Zone { zone, family } => (Kind::Zone, None, Id::parse(&zone), Some(family)),
        // Refused before: no recipe of the box declares a tile.
        Target::Recipe(_) => return Err(bad("Recipe declares no tile")),
    };
    let next = list
        .iter()
        .map(|w| w.display_order)
        .max()
        .map_or(0, |highest| highest.saturating_add(1));
    let widget = Widget {
        id,
        kind,
        label: new.label,
        icon: new.icon,
        config: new.config,
        equipment_id,
        zone_id,
        family,
        display_order: next,
        created_at,
    };
    list.push(widget.clone());
    if file_size(list) > MAX_WIDGETS_FILE_BYTES {
        list.pop();
        return Err(full());
    }
    Ok(widget)
}

/// Applies a patch to the widget at `at`: 409 `Dashboard is full` when the file would pass
/// `MAX_WIDGETS_FILE_BYTES`, the list then left as it was.
pub fn apply(list: &mut [Widget], at: usize, patch: Patch) -> Outcome<Widget> {
    let before = list[at].clone();
    let widget = &mut list[at];
    if let Some(label) = patch.label {
        widget.label = label;
    }
    if let Some(icon) = patch.icon {
        widget.icon = icon;
    }
    if let Some(config) = patch.config {
        widget.config = config;
    }
    if file_size(list) > MAX_WIDGETS_FILE_BYTES {
        list[at] = before;
        return Err(full());
    }
    Ok(list[at].clone())
}

/// Gives each listed id its index as `displayOrder` (an unknown id is ignored, an id listed twice
/// takes its last index, the widgets not listed keep theirs). True when one changed.
pub fn reorder(list: &mut [Widget], order: &[String]) -> bool {
    let mut changed = false;
    for (index, id) in order.iter().enumerate() {
        let Some(id) = Id::parse(id) else {
            continue;
        };
        if let Some(widget) = list.iter_mut().find(|w| w.id == id) {
            let index = index as i64;
            if widget.display_order != index {
                widget.display_order = index;
                changed = true;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn code(result: Outcome<impl std::fmt::Debug>) -> u16 {
        result.expect_err("a refusal").status
    }

    fn create(body: Value) -> Outcome<NewWidget> {
        parse_create(body.to_string().as_bytes())
    }

    const ID: &str = "7b1e3f0a-1c2d-4e5f-8a9b-0c1d2e3f4a5b";

    #[test]
    fn a_widget_is_serialised_as_sowels_json() {
        let widget = Widget {
            id: Id::parse(ID).unwrap(),
            kind: Kind::Zone,
            label: Some(String::new()),
            icon: None,
            config: Some(WidgetConfig::default()),
            equipment_id: None,
            zone_id: Some(Id::ROOT_ZONE),
            family: Some(Family::Lights),
            display_order: 3,
            created_at: 1_700_000_000_000,
        };
        assert_eq!(
            serde_json::to_value(&widget).unwrap(),
            json!({
                "id": ID,
                "type": "zone",
                "config": {},
                "zoneId": "00000000-0000-0000-0000-000000000001",
                "family": "lights",
                "displayOrder": 3,
                "createdAt": "2023-11-14T22:13:20.000Z",
            })
        );
    }

    #[test]
    fn a_create_body_missing_what_its_type_needs_is_400() {
        assert_eq!(code(create(json!({"type": "equipment"}))), 400);
        assert_eq!(code(create(json!({"type": "zone", "zoneId": ID}))), 400);
        assert_eq!(
            code(create(json!({"type": "zone", "family": "lights"}))),
            400
        );
        assert_eq!(code(create(json!({"type": "recipe"}))), 400);
        assert_eq!(code(create(json!({"type": "banana"}))), 400);
        assert_eq!(code(create(json!({}))), 400);
        assert_eq!(
            code(create(
                json!({"type": "zone", "zoneId": ID, "family": "awnings"})
            )),
            400
        );
        assert_eq!(code(parse_create(b"[]")), 400);
    }

    #[test]
    fn a_create_body_keeps_the_target_and_ignores_unknown_fields() {
        let new = create(json!({"type": "equipment", "equipmentId": ID, "nothing": 1})).unwrap();
        assert_eq!(new.target, Target::Equipment(ID.to_string()));
        let new = create(json!({"type": "recipe", "recipeInstanceId": ID})).unwrap();
        assert_eq!(new.target, Target::Recipe(ID.to_string()));
    }

    #[test]
    fn the_bounds_of_the_texts_are_400() {
        let base = |extra: Value| {
            let mut body = json!({"type": "equipment", "equipmentId": ID});
            body.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            create(body)
        };
        assert!(base(json!({"label": "é".repeat(64)})).is_ok());
        assert_eq!(code(base(json!({"label": "x".repeat(65)}))), 400);
        assert!(base(json!({"icon": "x".repeat(32)})).is_ok());
        assert_eq!(code(base(json!({"icon": "x".repeat(33)}))), 400);
        let nine: Vec<String> = (0..9).map(|i| format!("b{i}")).collect();
        assert_eq!(
            code(base(json!({"config": {"visibleBindings": nine}}))),
            400
        );
        let long = "x".repeat(33);
        assert_eq!(
            code(base(json!({"config": {"visibleBindings": [long]}}))),
            400
        );
        let accents = "é".repeat(32);
        assert!(base(json!({"config": {"visibleBindings": [accents]}})).is_ok());
        assert_eq!(code(base(json!({"config": {"visibleBindings": "x"}}))), 400);
        assert_eq!(code(base(json!({"config": {"timed": "yes"}}))), 400);
        assert_eq!(code(base(json!({"label": 3}))), 400);
    }

    #[test]
    fn a_config_keeps_its_two_keys_and_drops_the_others() {
        let new = create(json!({
            "type": "equipment", "equipmentId": ID,
            "config": {"visibleBindings": ["temperature"], "timed": true, "other": 1},
        }))
        .unwrap();
        let kept = serde_json::to_value(new.config.unwrap()).unwrap();
        assert_eq!(
            kept,
            json!({"visibleBindings": ["temperature"], "timed": true})
        );
    }

    #[test]
    fn a_patch_tells_absent_from_null_and_a_blank_body_is_no_change() {
        assert!(parse_patch(b"").unwrap().is_empty());
        assert!(parse_patch(b" \n").unwrap().is_empty());
        assert!(parse_patch(b"null").unwrap().is_empty());
        assert!(parse_patch(b"{}").unwrap().is_empty());
        let patch = parse_patch(br#"{"label":null,"icon":"sun","config":null}"#).unwrap();
        assert_eq!(patch.label, Some(None));
        assert_eq!(patch.icon, Some(Some("sun".to_string())));
        assert_eq!(patch.config, Some(None));
        assert_eq!(code(parse_patch(b"[1]")), 400);
    }

    #[test]
    fn an_order_body_is_a_bounded_array_of_non_empty_strings() {
        assert_eq!(parse_order(br#"{"order":["a","b"]}"#).unwrap().len(), 2);
        assert_eq!(code(parse_order(br#"{"order":[1]}"#)), 400);
        assert_eq!(code(parse_order(br#"{"order":[""]}"#)), 400);
        assert_eq!(code(parse_order(b"{}")), 400);
        let many = json!({"order": vec!["a"; MAX_WIDGETS + 1]}).to_string();
        assert_eq!(code(parse_order(many.as_bytes())), 400);
    }

    fn equipment(label: &str) -> NewWidget {
        NewWidget {
            target: Target::Equipment(ID.to_string()),
            label: Some(label.to_string()),
            icon: None,
            config: None,
        }
    }

    #[test]
    fn widgets_are_added_after_the_highest_order_up_to_the_cap() {
        let mut list = Vec::new();
        for n in 0..MAX_WIDGETS {
            let widget = add(&mut list, Id::ROOT_ZONE, equipment("a"), n as u64).unwrap();
            assert_eq!(widget.display_order, n as i64);
        }
        let refused = add(&mut list, Id::ROOT_ZONE, equipment("a"), 99).unwrap_err();
        assert_eq!(
            (refused.status, refused.message.as_str()),
            (409, "Dashboard is full")
        );
        assert_eq!(list.len(), MAX_WIDGETS);
    }

    #[test]
    fn a_change_past_the_file_cap_is_409_and_leaves_the_list() {
        let mut list = Vec::new();
        for _ in 0..MAX_WIDGETS {
            add(&mut list, Id::ROOT_ZONE, equipment(&"x".repeat(64)), 0).unwrap();
        }
        let patch = Patch {
            config: Some(Some(WidgetConfig {
                visible_bindings: Some(vec!["y".repeat(32); 8]),
                timed: None,
            })),
            ..Patch::default()
        };
        let mut refused = false;
        for at in 0..list.len() {
            let before = list.clone();
            match apply(&mut list, at, patch.clone()) {
                Ok(_) => assert!(file_size(&list) <= MAX_WIDGETS_FILE_BYTES),
                Err(e) => {
                    assert_eq!((e.status, e.message.as_str()), (409, "Dashboard is full"));
                    assert_eq!(list, before, "left as it was");
                    refused = true;
                    break;
                }
            }
        }
        assert!(refused, "the file cap was reached");
        // A widget that does not fit is refused and not kept either.
        let before = list.clone();
        while add(&mut list, Id::ROOT_ZONE, equipment(&"z".repeat(64)), 0).is_ok() {}
        assert!(file_size(&list) <= MAX_WIDGETS_FILE_BYTES);
        assert!(list.len() >= before.len());
    }

    #[test]
    fn a_reorder_gives_the_last_index_and_ignores_unknown_ids() {
        let a = Id::parse(ID).unwrap();
        let b = Id::parse("8b1e3f0a-1c2d-4e5f-8a9b-0c1d2e3f4a5b").unwrap();
        let mut list = Vec::new();
        add(&mut list, a, equipment("a"), 1).unwrap();
        add(&mut list, b, equipment("b"), 2).unwrap();
        let order = [
            b.to_string(),
            "nope".to_string(),
            a.to_string(),
            b.to_string(),
        ];
        assert!(reorder(&mut list, &order));
        let of = |id: Id| list.iter().find(|w| w.id == id).unwrap().display_order;
        assert_eq!((of(a), of(b)), (2, 3));
        assert!(!reorder(&mut list, &[]));
    }

    #[test]
    fn the_chunks_make_the_file_the_size_counts() {
        let mut list = Vec::new();
        add(&mut list, Id::parse(ID).unwrap(), equipment("a"), 0).unwrap();
        add(&mut list, Id::ROOT_ZONE, equipment("b"), 0).unwrap();
        let mut next = chunks(&list);
        let mut text = String::new();
        while let Some(chunk) = next().unwrap() {
            text.push_str(&chunk);
        }
        assert_eq!(text.len(), file_size(&list));
        assert_eq!(parse_file(&text).unwrap(), list);
    }
}
