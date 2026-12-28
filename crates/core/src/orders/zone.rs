//! A zone's orders (spec 072): Sowel's `ZONE_ORDERS` and `executeZoneOrder`
//! (`src/equipments/equipment-manager.ts`). The targets are listed under the home's lock; each is
//! then sent on its own, outside the lock, through the order path of an equipment (`prepare`, the
//! queue, the wait for the radio's answer), because the queue holds `MAX_ORDERS` orders of the API.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::prepare;
use crate::api::WAIT_MS;
use crate::devices::{DeviceWithDetails, lock};
use crate::equipments::{EquipmentType, light_modules, rules};
use crate::failure::{Failure, Outcome};
use crate::home::Home;

/// Orders sent for one zone order; the extra targets are not sent and count as errors.
pub const MAX_ZONE_ORDER_TARGETS: usize = 32;
/// The whole request's budget, in milliseconds: an order not sent before it is an error.
pub const ZONE_ORDER_DEADLINE_MS: u64 = 30_000;

/// Where a key takes its value from.
enum Source {
    Fixed(Fixed),
    Body,
}

#[derive(Clone, Copy)]
enum Fixed {
    Text(&'static str),
    Bool(bool),
}

struct Def {
    key: &'static str,
    types: &'static [&'static str],
    category: &'static str,
    source: Source,
    /// Every binding of the category (a two-channel light), else the first.
    every_channel: bool,
    /// The body carries a heater mode.
    heater_mode: bool,
}

const LIGHTS: &[&str] = &["light_onoff", "light_dimmable", "light_color"];
const DIMMABLE: &[&str] = &["light_dimmable", "light_color"];

const fn def(
    key: &'static str,
    types: &'static [&'static str],
    category: &'static str,
    source: Source,
) -> Def {
    Def {
        key,
        types,
        category,
        source,
        every_channel: false,
        heater_mode: false,
    }
}

/// Sowel's table; the keys of types the box has no equipment for are accepted and reach nothing.
const ZONE_ORDERS: [Def; 13] = [
    Def {
        every_channel: true,
        ..def(
            "allLightsOn",
            LIGHTS,
            "toggle_power",
            Source::Fixed(Fixed::Text("ON")),
        )
    },
    Def {
        every_channel: true,
        ..def(
            "allLightsOff",
            LIGHTS,
            "toggle_power",
            Source::Fixed(Fixed::Text("OFF")),
        )
    },
    def(
        "allLightsBrightness",
        DIMMABLE,
        "set_brightness",
        Source::Body,
    ),
    def(
        "allShuttersOpen",
        &["shutter"],
        "shutter_move",
        Source::Fixed(Fixed::Text("OPEN")),
    ),
    def(
        "allShuttersStop",
        &["shutter"],
        "shutter_move",
        Source::Fixed(Fixed::Text("STOP")),
    ),
    def(
        "allShuttersClose",
        &["shutter"],
        "shutter_move",
        Source::Fixed(Fixed::Text("CLOSE")),
    ),
    def(
        "allAwningsRetract",
        &["awning"],
        "shutter_move",
        Source::Fixed(Fixed::Text("OPEN")),
    ),
    def(
        "allAwningsStop",
        &["awning"],
        "shutter_move",
        Source::Fixed(Fixed::Text("STOP")),
    ),
    def(
        "allAwningsExtend",
        &["awning"],
        "shutter_move",
        Source::Fixed(Fixed::Text("CLOSE")),
    ),
    def(
        "allThermostatsPowerOn",
        &["thermostat"],
        "toggle_power",
        Source::Fixed(Fixed::Bool(true)),
    ),
    def(
        "allThermostatsPowerOff",
        &["thermostat"],
        "toggle_power",
        Source::Fixed(Fixed::Bool(false)),
    ),
    def(
        "allThermostatsSetpoint",
        &["thermostat"],
        "set_setpoint",
        Source::Body,
    ),
    Def {
        heater_mode: true,
        ..def(
            "allHeatersMode",
            &["heater"],
            "set_pilot_wire_mode",
            Source::Body,
        )
    },
];

/// Sowel's pilot-wire modes (`isPilotWireMode`).
const PILOT_WIRE_MODES: [&str; 6] = [
    "comfort",
    "comfort_minus_1",
    "comfort_minus_2",
    "eco",
    "frost_protection",
    "off",
];

/// One order to send: an equipment, its order alias, the value.
#[derive(Debug)]
struct Target {
    equipment: String,
    alias: String,
    value: Value,
}

/// The answer of a zone order: Sowel's `{executed, errors}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct ZoneOrderCount {
    pub executed: usize,
    pub errors: usize,
}

/// A zone order checked and listed, to run with the home's lock released.
#[derive(Debug)]
pub struct ZoneOrderTicket {
    key: &'static str,
    targets: Vec<Target>,
    /// Targets over `MAX_ZONE_ORDER_TARGETS`: not sent, counted as errors.
    over_cap: usize,
}

/// Whether an on/off order of a thermostat equipment is the thermostat's own, the one the room's
/// heating on / off reaches: the order of a thermostat device (Sowel hides the relay of a plug
/// beside it), under `power`. A binding made while an on/off had another name is under `state`, the
/// alias suggested then, and stays out of reach as it was (spec 126).
fn thermostat_switch(device: &DeviceWithDetails, alias: &str) -> bool {
    alias == "power" && rules::is_thermostat_device(&device.data, &device.orders)
}

/// The checks of Sowel, in its order (the zone is the route's), then the targets of the zone and
/// every zone under it. `value` is `Null` when the body gave none.
pub fn ticket(home: &Home, zone: &str, key: &str, value: &Value) -> Outcome<ZoneOrderTicket> {
    let zone_id = home
        .zones()
        .find(zone)
        .map(|z| z.id)
        .ok_or_else(|| Failure::new(404, "Zone not found"))?;
    let def = ZONE_ORDERS
        .iter()
        .find(|d| d.key == key)
        .ok_or_else(|| Failure::new(400, format!("Invalid zone order key: {key}")))?;
    let value = match &def.source {
        Source::Fixed(Fixed::Text(text)) => Value::from(*text),
        Source::Fixed(Fixed::Bool(flag)) => Value::from(*flag),
        Source::Body if value.is_null() => {
            return Err(Failure::new(
                400,
                format!("Zone order '{key}' requires a value in the request body"),
            ));
        }
        Source::Body => value.clone(),
    };
    if def.heater_mode
        && !value
            .as_str()
            .is_some_and(|m| PILOT_WIRE_MODES.contains(&m))
    {
        return Err(Failure::new(
            400,
            format!("Zone order '{key}' requires a heater mode"),
        ));
    }
    let mut targets = Vec::new();
    let mut over_cap = 0;
    // A heater's order comes from its wiring (Sowel's `heaterModeOrder`); the box does not carry it
    // for zone orders, so a heater mode reaches nothing.
    let sendable = !def.heater_mode;
    for item in home.equipments().list() {
        let equipment = &item.equipment;
        if !sendable
            || !equipment.enabled
            || !def.types.contains(&equipment.kind.as_str())
            || !home.zones().is_within(&equipment.zone_id, &zone_id)
        {
            continue;
        }
        let mut matching = item.order_bindings.iter().filter(|binding| {
            home.devices
                .order_of(&binding.device_order_id)
                .is_some_and(|(device, order)| {
                    order.category.as_deref() == Some(def.category)
                        && (equipment.kind != EquipmentType::Thermostat
                            || def.category != "toggle_power"
                            || home
                                .devices
                                .get_by_id(&device.id)
                                .is_some_and(|d| thermostat_switch(d, &binding.alias)))
                })
        });
        // A room's brightness reaches every dimmer of a light, each at its share (spec 122).
        if def.category == "set_brightness"
            && let Some(first) = matching.clone().next()
            && let Some(sends) =
                light_modules::dimmer_sends(&home.devices, item, &first.alias, &value)
        {
            for (alias, value) in sends {
                if targets.len() >= MAX_ZONE_ORDER_TARGETS {
                    over_cap += 1;
                    continue;
                }
                targets.push(Target {
                    equipment: equipment.id.to_string(),
                    alias: alias.to_string(),
                    value,
                });
            }
            continue;
        }
        let chosen: Vec<_> = if def.every_channel {
            matching.collect()
        } else {
            matching.next().into_iter().collect()
        };
        // The equipment's order goes to every binding under its alias (one order of the box
        // covers the channels of a multi-device equipment): an alias is sent once.
        let mut aliases: Vec<&str> = Vec::new();
        for binding in chosen {
            if aliases.contains(&&*binding.alias) {
                continue;
            }
            aliases.push(&binding.alias);
            if targets.len() >= MAX_ZONE_ORDER_TARGETS {
                over_cap += 1;
                continue;
            }
            targets.push(Target {
                equipment: equipment.id.to_string(),
                alias: binding.alias.to_string(),
                value: value.clone(),
            });
        }
    }
    if over_cap > 0 {
        log::warn!("zone order {key}: {over_cap} targets over the {MAX_ZONE_ORDER_TARGETS} sent");
    }
    Ok(ZoneOrderTicket {
        key: def.key,
        targets,
        over_cap,
    })
}

/// How long a target waits for a free slot of the order queue (two slots, `MAX_ORDERS`) when another
/// request's order holds it, and the step between two tries.
const BUSY_RETRY: Duration = Duration::from_millis(1500);
const BUSY_STEP: Duration = Duration::from_millis(50);

impl ZoneOrderTicket {
    /// Sends the targets one at a time, the home's lock taken only to prepare and queue each and
    /// released while its answer is awaited. `deadline_ms`: the whole request's budget; a target
    /// not sent before it counts in `errors`.
    pub fn run(self, home: &Mutex<Home>, now: u64, deadline_ms: u64) -> ZoneOrderCount {
        let started = Instant::now();
        let budget = Duration::from_millis(deadline_ms);
        let mut executed = 0;
        let mut errors = self.over_cap;
        for target in &self.targets {
            let left = budget.saturating_sub(started.elapsed());
            if left.is_zero() {
                errors += 1;
                continue;
            }
            // A full queue (another request's order in flight) is retried for a short while
            // within the deadline, so a second client's command is not counted as failures.
            let retry_until = started.elapsed() + BUSY_RETRY.min(left);
            let wait = loop {
                let pushed = {
                    let guard = lock(home);
                    match prepare(&guard, &target.equipment, &target.alias, &target.value) {
                        Ok(request) => {
                            // The queue's clock when it has one, else the request's time moved on.
                            let moved = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
                            let at = guard.orders().now().unwrap_or(now.saturating_add(moved));
                            Some(guard.orders().push_waited(request, at))
                        }
                        Err(e) => {
                            log::warn!("zone order {}: {}", self.key, e.message);
                            None
                        }
                    }
                };
                match pushed {
                    None => break None,
                    Some(Ok(wait)) => break Some(Ok(wait)),
                    Some(Err(busy)) => {
                        if started.elapsed() >= retry_until {
                            break Some(Err(busy));
                        }
                        std::thread::sleep(BUSY_STEP);
                    }
                }
            };
            let Some(wait) = wait else {
                errors += 1;
                continue;
            };
            let answer = match wait {
                Ok(wait) => wait.wait(left.min(Duration::from_millis(WAIT_MS))),
                Err(_) => Err("busy".to_string()),
            };
            match answer {
                Ok(()) => executed += 1,
                Err(reason) => {
                    log::warn!("zone order {}: {reason}", self.key);
                    errors += 1;
                }
            }
        }
        ZoneOrderCount { executed, errors }
    }
}
