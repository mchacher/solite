//! `/history` (Sowel's `src/api/routes/history.ts`, spec 067, rewritten on the ring by spec 116):
//! the three read routes the box serves from its history store: the aliases of an equipment (from
//! RAM), the 24 h sparkline, and the time series with `from`, `to` and `aggregation`. The two that
//! read the flash return `Reply::HistoryRead`: the caller lets the home go, then runs
//! [`HistoryTicket::answer`], so a slow read never holds the lock. Sowel's `status`, `retention`,
//! `bindings`, the `PUT` flag and the zone sparkline are InfluxDB's or a per-binding setting the
//! box does not have.

use serde_json::json;

use super::{Reply, Request, Response, error, json as reply, method_not_allowed};
use crate::devices::{Id, ValueType, parse_iso};
use crate::history::{Aggregation, Ask, HistoryTicket};
use crate::home::Home;

pub fn route(home: &Home, segments: &[&str], request: &Request, query: &str, now: u64) -> Reply {
    if request.method != "GET" {
        return Reply::Whole(method_not_allowed());
    }
    match segments {
        ["history", "sparkline", id, alias] => {
            let Some(equipment) = equipment(home, id) else {
                return Reply::Whole(error(404, "Equipment not found"));
            };
            let plan = home.history_plan(&equipment, &decode(alias), now);
            Reply::HistoryRead(HistoryTicket::new(plan, Ask::Sparkline))
        }
        ["history", id] => {
            let Some(equipment) = equipment(home, id) else {
                return Reply::Whole(error(404, "Equipment not found"));
            };
            Reply::Whole(reply(
                200,
                &json!({"aliases": home.history_aliases(&equipment)}),
            ))
        }
        ["history", id, alias] => series(home, id, &decode(alias), query, now),
        _ => Reply::Whole(error(404, "Not found")),
    }
}

impl HistoryTicket {
    /// The whole answer as one response (the plain handler and the tests): the ring read, the body
    /// written as text (no JSON tree, D140's rule). The host and the box send `stream`'s chunks
    /// as they come instead, so the largest answers are never held whole.
    pub fn response(self) -> Response {
        Response {
            status: 200,
            body: Some(self.answer()),
        }
    }
}

fn equipment(home: &Home, id: &str) -> Option<Id> {
    home.equipments().get(id).map(|e| e.equipment.id)
}

fn series(home: &Home, id: &str, alias: &str, query: &str, now: u64) -> Reply {
    let Some(item) = home.equipments().get(id) else {
        return Reply::Whole(error(404, "Equipment not found"));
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
            return Reply::Whole(error(
                400,
                "Invalid aggregation. Must be: raw, 1h, 1d, or auto",
            ));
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
        return Reply::Whole(error(400, "Invalid from or to"));
    };
    // The binding gives the type and the category; an alias bound to nothing is a number.
    let binding = item.data_bindings.iter().find(|b| *b.alias == *alias);
    let data = binding.and_then(|b| home.devices.data_of(&b.device_data_id));
    let value_type = data.map_or(ValueType::Number, |(_, d)| d.value_type);
    let category = binding
        .zip(data)
        .map(|(b, (_, d))| item.category_of(b, d).to_string());
    let plan = home.history_plan(&item.equipment.id, alias, now);
    Reply::HistoryRead(HistoryTicket::new(
        plan,
        Ask::Series {
            from,
            to,
            aggregation,
            data_type: value_type.as_str(),
            category,
        },
    ))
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
