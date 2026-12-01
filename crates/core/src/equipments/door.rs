//! A door's state, as Sowel's `src/shared/door-state.ts` (spec 190) reads it: the word of the
//! binding aliased `state` when it is one of the five known words, else the position. The zone
//! counts the doors with it (`doorsTotal`, `doorsOpen`).

use serde_json::Value;

/// What a door is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorState {
    Open,
    Closed,
    /// Opening or closing.
    Moving,
    Fault,
    Unknown,
}

impl DoorState {
    /// Whether the zone counts the door as open: everything but `closed` and `unknown` (a door
    /// that moves or is faulty is not known to be shut).
    pub fn counts_open(self) -> bool {
        !matches!(self, DoorState::Closed | DoorState::Unknown)
    }
}

/// The state of a door from its readings, each `(alias, category, value)`. The word of the
/// binding aliased `state` when it is a string among `OPEN`, `CLOSED`, `OPENING`, `CLOSING`,
/// `FAULT` (trimmed, any case; a word Sowel does not know is ignored), else the position (a
/// numeric binding of category `shutter_position` or aliased `position`: above 0 is open), else
/// `Unknown`.
pub fn door_state<'a>(
    readings: impl IntoIterator<Item = (&'a str, &'a str, &'a Value)>,
) -> DoorState {
    let mut position: Option<f64> = None;
    let mut word: Option<DoorState> = None;
    // Sowel reads the first string binding aliased `state` only.
    let mut word_seen = false;
    for (alias, category, value) in readings {
        if alias == "state"
            && !word_seen
            && let Some(text) = value.as_str()
        {
            word_seen = true;
            word = match text.trim().to_ascii_uppercase().as_str() {
                "OPEN" => Some(DoorState::Open),
                "CLOSED" => Some(DoorState::Closed),
                "OPENING" | "CLOSING" => Some(DoorState::Moving),
                "FAULT" => Some(DoorState::Fault),
                _ => None,
            };
        }
        if position.is_none()
            && (category == "shutter_position" || alias == "position")
            && let Some(number) = value.as_f64()
        {
            position = Some(number);
        }
    }
    if let Some(state) = word {
        return state;
    }
    match position {
        Some(p) if p > 0.0 => DoorState::Open,
        Some(_) => DoorState::Closed,
        None => DoorState::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_word_wins_over_the_position() {
        let word = json!(" opening ");
        let position = json!(0);
        let state = door_state([
            ("state", "generic", &word),
            ("position", "shutter_position", &position),
        ]);
        assert_eq!(state, DoorState::Moving);
    }

    #[test]
    fn an_unknown_word_is_ignored() {
        let word = json!("AJAR");
        let position = json!(40);
        let state = door_state([
            ("state", "generic", &word),
            ("position", "shutter_position", &position),
        ]);
        assert_eq!(state, DoorState::Open);
    }

    #[test]
    fn a_numeric_state_is_not_a_word() {
        let value = json!(0);
        assert_eq!(
            door_state([("state", "generic", &value)]),
            DoorState::Unknown
        );
    }
}
