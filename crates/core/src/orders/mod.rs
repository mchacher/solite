//! Orders (spec 011): an equipment's order alias turned into commands for its Zigbee devices,
//! the queue that carries them from whoever asks (the API, or the core itself) to the radio
//! loop, and the runner that sends them there. No I/O of its own: the radio loop gives the radio,
//! the time comes from the caller.

mod note;
mod queue;
mod resolve;
mod runner;
mod vmc;
mod zone;

pub use note::{OrderNote, Why};
pub use queue::{
    Busy, Clock, DEADLINE_MS, MAX_ORDERS, MAX_UNATTENDED, MAX_WAIT_MS, OrderQueue, OrderReply,
    OrderResult, OrderWait, Queued, Seat,
};
pub(crate) use resolve::{DEFAULT_ENDPOINT, parse_eui64};
pub use resolve::{commands_for, prepare};
pub use runner::OrderRunner;
pub use vmc::{SpeedStep, normalize_speed, plan_speed, prepare_speed};
pub use zone::{
    MAX_ZONE_ORDER_TARGETS, ZONE_ORDER_DEADLINE_MS, ZoneOrderCount, ZoneOrderTicket,
    ticket as zone_order_ticket,
};

use std::sync::Arc;

use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::devices::Id;
use crate::radio::zcl;

/// Who gave an order (Sowel's `OrderSource`, `src/shared/types.ts` T:1550-1560): only a recipe
/// of the core gives orders itself, so only that kind exists here. An order of the API has none
/// (Sowel's `manual`, `button`, `external`... need an authenticated user or a channel).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum OrderSource {
    Recipe {
        instance_id: Id,
        /// The recipe's `RecipeInfo.name`, a text shared with the recipe's entry in the engine.
        #[serde(serialize_with = "shared_text")]
        recipe_name: Arc<str>,
        #[serde(serialize_with = "shared_text")]
        recipe_id: Arc<str>,
    },
}

/// A shared text as the JSON string it is.
fn shared_text<S: Serializer>(text: &Arc<str>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(text)
}

/// One command for one device of an order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceCommand {
    /// The device, most significant byte first.
    pub eui64: [u8; 8],
    /// The node address its record has; `None` when the record has none.
    pub nwk: Option<u16>,
    /// The endpoint the command goes to.
    pub endpoint: u8,
    pub command: zcl::Command,
}

/// One step of an ordered request (spec 094): a relay role (`low`, `high`) switched to a value,
/// made of `commands` consecutive commands of the request, one per binding under the role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderStep {
    /// The role: `true` for `high`, `false` for `low`.
    pub high: bool,
    pub value: bool,
    /// How many of the request's commands the step has (0 when every device of the role is gone;
    /// at most the bindings of an equipment, 8).
    pub commands: u8,
}

impl OrderStep {
    /// The role's alias (`low` or `high`), what the step's events say.
    pub fn alias(&self) -> &'static str {
        if self.high { "high" } else { "low" }
    }
}

/// The steps of an ordered request, in the order they are sent; the request's commands are the
/// steps' commands, flattened. A ventilation's plan has at most two steps, held inline: the
/// request stays small (a queue holds up to 34 of them, the memory ceiling counts them) and
/// needs no allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderedSteps {
    steps: [OrderStep; 2],
    len: u8,
}

impl OrderedSteps {
    /// `None` for more than two steps.
    pub fn new(steps: &[OrderStep]) -> Option<Self> {
        if steps.len() > 2 {
            return None;
        }
        let mut held = [OrderStep {
            high: false,
            value: false,
            commands: 0,
        }; 2];
        held[..steps.len()].copy_from_slice(steps);
        Some(OrderedSteps {
            steps: held,
            len: steps.len() as u8,
        })
    }

    pub fn as_slice(&self) -> &[OrderStep] {
        &self.steps[..usize::from(self.len)]
    }
}

/// An order, validated and resolved, ready for the radio: the commands of the devices bound under
/// its alias (at most the bindings of an equipment).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderRequest {
    pub equipment: Id,
    pub alias: String,
    /// The value as it was given (the API's raw value, a recipe's `"ON"` or `"OFF"`): what the
    /// order's outcome event says.
    pub value: Value,
    /// Who gave it: `None` for an order of the API.
    pub source: Option<OrderSource>,
    pub commands: Vec<DeviceCommand>,
    /// `None` for every order but a ventilation's `speed`: the commands are then sent in parallel
    /// and the order is done when one device took it. `Some`: the commands are sent one after
    /// the other, the next only when the previous was acknowledged, the order is done only when
    /// every command succeeded, and the first failure ends it.
    pub ordered: Option<OrderedSteps>,
}
