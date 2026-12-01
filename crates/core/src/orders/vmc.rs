//! A ventilation's `speed` order (spec 094), as Sowel's spec 153 (`src/equipments/vmc-controller.ts`:
//! `normalizeVmcSpeed`, `planSpeedTransition`; `executeVmcSpeed` in `equipment-manager.ts`): a
//! logical order with no device binding, resolved into the commands of the relays bound as `low`
//! and `high`. Safety: the two speeds are the two windings of one motor and must never be
//! energised together, so the steps are always break before make, and the runner sends them one
//! after the other (`OrderRequest::ordered`).

use serde_json::Value;

use super::{OrderRequest, OrderStep, OrderedSteps, commands_for};
use crate::devices::{Devices, Id};
use crate::equipments::OrderBinding;
use crate::failure::{Failure, Outcome};

/// The speed of a ventilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Off,
    V1,
    V2,
}

impl Speed {
    /// The word Sowel uses (`off`, `v1`, `v2`).
    pub fn as_str(self) -> &'static str {
        match self {
            Speed::Off => "off",
            Speed::V1 => "v1",
            Speed::V2 => "v2",
        }
    }
}

/// One relay step: the role (`low` or `high`) switched to a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeedStep {
    pub role: &'static str,
    pub on: bool,
}

/// JavaScript's `String(value)`, for Sowel's message.
fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(js_string).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
        other => other.to_string(),
    }
}

/// Sowel's `normalizeVmcSpeed`: `false` or `0` is off, `true` or `1` v1, `2` v2; a text (trimmed,
/// any case) `off`/`0`, `v1`/`on`/`1`/`low`, `v2`/`2`/`high`. Anything else is 400.
pub fn normalize_speed(value: &Value) -> Outcome<Speed> {
    let known = match value {
        Value::Bool(false) => Some(Speed::Off),
        Value::Bool(true) => Some(Speed::V1),
        Value::Number(number) => match number.as_f64() {
            Some(0.0) => Some(Speed::Off),
            Some(1.0) => Some(Speed::V1),
            Some(2.0) => Some(Speed::V2),
            _ => None,
        },
        Value::String(text) => match text.trim().to_lowercase().as_str() {
            "off" | "0" => Some(Speed::Off),
            "v1" | "on" | "1" | "low" => Some(Speed::V1),
            "v2" | "2" | "high" => Some(Speed::V2),
            _ => None,
        },
        _ => None,
    };
    known.ok_or_else(|| {
        Failure::new(
            400,
            format!(
                "Invalid VMC speed: {} (expected off, v1 or v2)",
                js_string(value)
            ),
        )
    })
}

/// Sowel's `planSpeedTransition`: the relay steps to reach `target`, the break (off) step always
/// before the make (on) step, whatever the present state. 400 for `v2` with no `high` relay.
pub fn plan_speed(target: Speed, has_high: bool) -> Outcome<Vec<SpeedStep>> {
    let step = |role, on| SpeedStep { role, on };
    Ok(match (target, has_high) {
        (Speed::Off, true) => vec![step("high", false), step("low", false)],
        (Speed::Off, false) => vec![step("low", false)],
        (Speed::V1, true) => vec![step("high", false), step("low", true)],
        (Speed::V1, false) => vec![step("low", true)],
        (Speed::V2, true) => vec![step("low", false), step("high", true)],
        (Speed::V2, false) => {
            return Err(Failure::new(
                400,
                "This VMC has no high-speed relay: V2 is unavailable",
            ));
        }
    })
}

/// The `speed` order of a ventilation resolved whole, before anything is sent: 400 for a value
/// that is no speed or `v2` without a `high` relay, 404 `Order alias not found: low` (or `high`)
/// for a role with no binding, 400 `Invalid value for <role>`. The request's value is the
/// normalised speed; its commands are the steps' commands, one per binding of the role, flattened.
/// `order_bindings` are all the equipment's order bindings (a role may hold several: the home
/// keeps one alias once per equipment today, but the rule does not rely on it).
pub fn prepare_speed(
    devices: &Devices,
    order_bindings: &[OrderBinding],
    equipment: Id,
    value: &Value,
) -> Outcome<OrderRequest> {
    let target = normalize_speed(value)?;
    let of_role = |role: &str| -> Vec<OrderBinding> {
        order_bindings
            .iter()
            .filter(|b| b.alias == role)
            .cloned()
            .collect()
    };
    let has_high = !of_role("high").is_empty();
    let mut steps = Vec::new();
    let mut commands = Vec::new();
    for step in plan_speed(target, has_high)? {
        let bindings = of_role(step.role);
        if bindings.is_empty() {
            return Err(Failure::new(
                404,
                format!("Order alias not found: {}", step.role),
            ));
        }
        let step_commands = commands_for(devices, &bindings, step.role, &Value::Bool(step.on))?;
        steps.push(OrderStep {
            high: step.role == "high",
            value: step.on,
            commands: u8::try_from(step_commands.len()).unwrap_or(u8::MAX),
        });
        commands.extend(step_commands);
    }
    Ok(OrderRequest {
        equipment,
        alias: "speed".to_string(),
        value: Value::String(target.as_str().to_string()),
        source: None,
        commands,
        ordered: OrderedSteps::new(&steps),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SPEEDS: [Speed; 3] = [Speed::Off, Speed::V1, Speed::V2];

    /// The two relays `(low, high)` for a speed, as the motor sees them.
    fn relays_of(speed: Speed) -> (bool, bool) {
        (speed == Speed::V1, speed == Speed::V2)
    }

    /// Applies the steps one by one to the model of the two relays; after each one, the relays
    /// that are commanded on. Returns the states seen (the start excluded) and the end.
    fn apply(start: (bool, bool), steps: &[SpeedStep]) -> Vec<(bool, bool)> {
        let mut now = start;
        let mut seen = Vec::new();
        for step in steps {
            match step.role {
                "low" => now.0 = step.on,
                "high" => now.1 = step.on,
                other => panic!("unknown role {other}"),
            }
            seen.push(now);
        }
        seen
    }

    #[test]
    fn from_every_present_speed_to_every_target_the_relays_are_never_both_on_and_end_on_target() {
        for from in SPEEDS {
            for target in SPEEDS {
                let steps = plan_speed(target, true).unwrap();
                let seen = apply(relays_of(from), &steps);
                for (low, high) in &seen {
                    assert!(
                        !(*low && *high),
                        "{from:?} to {target:?}: both on at {seen:?}"
                    );
                }
                assert_eq!(
                    *seen.last().unwrap(),
                    relays_of(target),
                    "{from:?} to {target:?}"
                );
                // The break (off) steps all come before the make (on) step.
                let first_make = steps.iter().position(|s| s.on);
                if let Some(make) = first_make {
                    assert!(steps[..make].iter().all(|s| !s.on));
                    assert!(steps[make..].iter().all(|s| s.on));
                }
            }
        }
    }

    #[test]
    fn from_both_relays_on_after_the_first_step_at_most_one_is_on_and_the_end_is_the_target() {
        for target in SPEEDS {
            let steps = plan_speed(target, true).unwrap();
            let seen = apply((true, true), &steps);
            let (low, high) = seen[0];
            assert!(!(low && high), "{target:?}: {seen:?}");
            assert_eq!(*seen.last().unwrap(), relays_of(target), "{target:?}");
        }
        // `v2` is `low` off, then `high` on.
        let v2 = plan_speed(Speed::V2, true).unwrap();
        assert_eq!(
            v2,
            [
                SpeedStep {
                    role: "low",
                    on: false
                },
                SpeedStep {
                    role: "high",
                    on: true
                }
            ]
        );
    }

    #[test]
    fn with_one_relay_off_and_v1_switch_low_and_v2_is_refused() {
        assert_eq!(
            plan_speed(Speed::Off, false).unwrap(),
            [SpeedStep {
                role: "low",
                on: false
            }]
        );
        assert_eq!(
            plan_speed(Speed::V1, false).unwrap(),
            [SpeedStep {
                role: "low",
                on: true
            }]
        );
        let error = plan_speed(Speed::V2, false).unwrap_err();
        assert_eq!(
            (error.status, error.message.as_str()),
            (400, "This VMC has no high-speed relay: V2 is unavailable")
        );
    }

    #[test]
    fn the_values_of_sowels_normalize_vmc_speed_give_off_v1_or_v2() {
        let cases = [
            (json!(false), Speed::Off),
            (json!(0), Speed::Off),
            (json!(true), Speed::V1),
            (json!(1), Speed::V1),
            (json!(2), Speed::V2),
            (json!("OFF"), Speed::Off),
            (json!(" v1 "), Speed::V1),
            (json!("on"), Speed::V1),
            (json!("low"), Speed::V1),
            (json!("high"), Speed::V2),
            (json!("2"), Speed::V2),
        ];
        for (value, speed) in cases {
            assert_eq!(normalize_speed(&value).unwrap(), speed, "{value}");
        }
    }

    #[test]
    fn a_value_that_is_no_speed_is_a_400_with_sowels_text() {
        for (value, shown) in [
            (json!(null), "null"),
            (json!(3), "3"),
            (json!("fast"), "fast"),
            (json!({}), "[object Object]"),
        ] {
            let error = normalize_speed(&value).unwrap_err();
            assert_eq!(error.status, 400);
            assert_eq!(
                error.message,
                format!("Invalid VMC speed: {shown} (expected off, v1 or v2)")
            );
        }
    }
}
