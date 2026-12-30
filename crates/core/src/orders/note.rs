//! What the log of a recipe says of an order it gave that failed. The orders wait in the queue
//! (`queue.rs`) until the home writes their lines.

use std::fmt;

use serde_json::Value;

use crate::devices::Id;
use crate::radio::CommandFailure;

/// Why an order failed, as its entry in the queue keeps it (two bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    NoAnswer,
    Refused(u8),
    Busy,
    UnknownAddress,
    Radio,
}

impl From<&CommandFailure> for Why {
    fn from(failure: &CommandFailure) -> Self {
        match failure {
            CommandFailure::NoAnswer => Why::NoAnswer,
            CommandFailure::Refused(status) => Why::Refused(*status),
            CommandFailure::Busy => Why::Busy,
            CommandFailure::UnknownAddress => Why::UnknownAddress,
            CommandFailure::Radio(_) => Why::Radio,
        }
    }
}

impl fmt::Display for Why {
    /// The texts of `CommandFailure`, but for the radio's own, which says no more here.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Why::NoAnswer => CommandFailure::NoAnswer.fmt(f),
            Why::Refused(status) => CommandFailure::Refused(*status).fmt(f),
            Why::Busy => CommandFailure::Busy.fmt(f),
            Why::UnknownAddress => CommandFailure::UnknownAddress.fmt(f),
            Why::Radio => write!(f, "radio error"),
        }
    }
}

/// A line for the log of the recipe instance that gave an order: it failed.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderNote {
    pub instance: Id,
    pub equipment: Id,
    pub alias: String,
    pub value: Value,
    pub why: Why,
}

impl OrderNote {
    /// The line, with the equipment's name (the form of Sowel's `Order not confirmed` alarm).
    pub fn line(&self, name: &str) -> String {
        let value = match &self.value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        format!(
            "Order not confirmed: {name} {} → {value} ({})",
            self.alias, self.why
        )
    }
}
