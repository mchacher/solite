//! `GET /health` (Sowel's `src/api/routes/health.ts`, spec 065): the same route, the same two
//! answers. Anonymous it is liveness only, `{status, uptime: {ms, human}}`, for an uptime monitor;
//! with a live token it adds `integrations`, `devices`, `version` and Solite's own `mode`
//! (`normal` or `safe`, D129: Sowel tells the box's safe mode from it). It never answers 401: a
//! token that is absent, wrong or expired gets the anonymous answer. With a live token and while
//! the box's clock is not set, `"clockSet": false` too (Solite's own; absent once it is).

use serde_json::{Value, json};

use super::{Response, json as reply, method_not_allowed};
use crate::devices::DeviceStatus;
use crate::home::Home;
use crate::supervisor::Mode;

/// Sowel's `formatUptime`: `2d 3h 4m`, `3h 4m`, `4m 5s`, `5s`.
pub fn format_uptime(ms: u64) -> String {
    let seconds = ms / 1000;
    let minutes = seconds / 60;
    let hours = minutes / 60;
    let days = hours / 24;
    if days > 0 {
        format!("{days}d {}h {}m", hours % 24, minutes % 60)
    } else if hours > 0 {
        format!("{hours}h {}m", minutes % 60)
    } else if minutes > 0 {
        format!("{minutes}m {}s", seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

/// `authenticated`: the caller proved it is inside (a live token). The box's one integration is
/// `solite` (its radio and engine): `connected`, or `error` while the safe mode holds the engine
/// stopped.
pub fn answer(home: &Home, method: &str, authenticated: bool) -> Response {
    if method != "GET" {
        return method_not_allowed();
    }
    let ms = u64::try_from(home.uptime().as_millis()).unwrap_or(u64::MAX);
    let mut body = json!({
        "status": "ok",
        "uptime": {"ms": ms, "human": format_uptime(ms)},
    });
    if authenticated {
        let (mut online, mut offline, mut unknown) = (0u32, 0u32, 0u32);
        let devices = home.devices_list();
        for item in devices {
            match item.device.status {
                DeviceStatus::Online => online += 1,
                DeviceStatus::Offline => offline += 1,
                DeviceStatus::Unknown => unknown += 1,
            }
        }
        let normal = home.supervision().mode == Mode::Normal;
        let status = if normal { "connected" } else { "error" };
        // Both safe modes are `safe`: the bare one has no account, so no token reaches here.
        let mode = if normal { "normal" } else { "safe" };
        if let Value::Object(map) = &mut body {
            map.insert("integrations".into(), json!({"solite": {"status": status}}));
            map.insert(
                "devices".into(),
                json!({
                    "total": devices.len(),
                    "online": online,
                    "offline": offline,
                    "unknown": unknown,
                }),
            );
            map.insert("version".into(), json!(crate::VERSION));
            map.insert("mode".into(), json!(mode));
            if home.clock_unset() {
                map.insert("clockSet".into(), json!(false));
            }
        }
    }
    reply(200, &body)
}
