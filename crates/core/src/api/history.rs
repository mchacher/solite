//! `/history` (Sowel's `src/api/routes/history.ts`, spec 067): the three read routes that the box
//! can serve from its 24 hours in RAM: the aliases of an equipment, the 24 h sparkline, and the
//! time series with `from`, `to` and `aggregation`. Sowel's `status`, `retention`, `bindings`
//! and the zone sparkline are InfluxDB's or a per-binding setting the box does not have.

use serde_json::{Map, Value, json};

use super::{Request, Response, error, json as reply, method_not_allowed};
use crate::devices::{Id, ValueType, format_iso, parse_iso};
use crate::history::Aggregation;
use crate::home::Home;

pub fn route(home: &Home, segments: &[&str], request: &Request, query: &str, now: u64) -> Response {
    if request.method != "GET" {
        return method_not_allowed();
    }
    match segments {
        ["history", "sparkline", id, alias] => {
            let Some(equipment) = equipment(home, id) else {
                return error(404, "Equipment not found");
            };
            let alias = decode(alias);
            reply(
                200,
                &json!({"values": home.history().sparkline(&equipment, &alias, now)}),
            )
        }
        ["history", id] => {
            let Some(equipment) = equipment(home, id) else {
                return error(404, "Equipment not found");
            };
            reply(
                200,
                &json!({"aliases": home.history().aliases(&equipment, now)}),
            )
        }
        ["history", id, alias] => series(home, id, &decode(alias), query, now),
        _ => error(404, "Not found"),
    }
}

fn equipment(home: &Home, id: &str) -> Option<Id> {
    home.equipments().get(id).map(|e| e.equipment.id)
}

fn series(home: &Home, id: &str, alias: &str, query: &str, now: u64) -> Response {
    let Some(item) = home.equipments().get(id) else {
        return error(404, "Equipment not found");
    };
    let param = |name: &str| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
            .map(decode)
            .filter(|v| !v.is_empty())
    };
    let aggregation = match param("aggregation").as_deref() {
        None | Some("auto") => Aggregation::Auto,
        Some("raw") => Aggregation::Raw,
        Some("1h") => Aggregation::Hour,
        Some("1d") => Aggregation::Day,
        Some(_) => {
            return error(400, "Invalid aggregation. Must be: raw, 1h, 1d, or auto");
        }
    };
    let from = match param("from") {
        None => Some(now.saturating_sub(86_400_000)),
        Some(text) => date(&text, now),
    };
    let to = match param("to") {
        None => Some(now),
        Some(text) => date(&text, now),
    };
    let (Some(from), Some(to)) = (from, to) else {
        return error(400, "Invalid from or to");
    };
    // The binding gives the type and the category; an alias bound to nothing is a number.
    let binding = item.data_bindings.iter().find(|b| *b.alias == *alias);
    let data = binding.and_then(|b| home.devices.data_of(&b.device_data_id));
    let value_type = data.map_or(ValueType::Number, |(_, d)| d.value_type);
    let category = binding
        .zip(data)
        .map(|(b, (_, d))| item.category_of(b, d).to_string());
    let (points, resolution) = home.history().query(
        &item.equipment.id,
        alias,
        category.as_deref(),
        (from, to),
        aggregation,
        now,
    );
    let points: Vec<Value> = points
        .iter()
        .map(|p| {
            let mut point = Map::new();
            point.insert("time".into(), json!(format_iso(p.time)));
            point.insert("value".into(), json!(p.value));
            if let Some(min) = p.min {
                point.insert("min".into(), json!(min));
            }
            if let Some(max) = p.max {
                point.insert("max".into(), json!(max));
            }
            Value::Object(point)
        })
        .collect();
    let mut body = Map::new();
    body.insert("points".into(), Value::Array(points));
    body.insert("resolution".into(), json!(resolution.as_str()));
    body.insert("dataType".into(), json!(value_type.as_str()));
    if let Some(category) = category {
        body.insert("category".into(), json!(category));
    }
    reply(200, &Value::Object(body))
}

/// Sowel's `parseFrom`: relative (`-30m`, `-24h`, `-7d`) or an ISO date; `None` for anything else.
fn date(text: &str, now: u64) -> Option<u64> {
    if let Some(rest) = text.strip_prefix('-') {
        let unit = rest.chars().last()?;
        let amount: u64 = rest[..rest.len() - unit.len_utf8()].parse().ok()?;
        let ms = match unit {
            'm' => 60_000,
            'h' => 3_600_000,
            'd' => 86_400_000,
            _ => return None,
        };
        return Some(now.saturating_sub(amount.saturating_mul(ms)));
    }
    // `2026-11-29T10:00:00Z` is the same date as `...00.000Z`.
    if text.len() == 20 && text.ends_with('Z') {
        return parse_iso(&format!("{}.000Z", &text[..19]));
    }
    parse_iso(text)
}

/// A path or query part with its `%XX` escapes decoded (a colon in a date is often one).
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = text.get(i + 1..i + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
