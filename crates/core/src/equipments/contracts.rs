//! One contract per equipment type (spec 127; Sowel's spec 271, `src/shared/equipment-contracts.ts`):
//! for each type with rules, the roles its bindings play and what each reads and accepts. The
//! binding plan, the recognition and the interface's form all come from this table: a test writes it
//! as `ui/src/lib/equipment-contracts.json`, which the interface loads, and holds the two equal.
//! `tests/sowel_contract.rs` holds it to Sowel's own table.
//!
//! What is here is what a device of the box can give. The ten other types have no contract: nothing
//! is proposed for them, their bindings are added by hand. A role is stored in every binding as its
//! alias: it is never renamed. The table lives in the flash.

use super::EquipmentType::{self, *};

/// What one role reads and accepts.
#[derive(Debug, Clone, Copy)]
pub struct Role {
    /// The binding's alias.
    pub role: &'static str,
    pub data: &'static [&'static str],
    pub orders: &'static [&'static str],
    /// The device keys that say the role when the category does not, and those of the orders a
    /// type that is not bound by channel takes.
    pub keys: &'static [&'static str],
    /// The reading keeps its device's key as alias. It is the whole device's, not a channel's: one
    /// output of a relay that has several does not take it (`propose::plan`).
    pub own_key: bool,
    /// What the equipment draws beside its job (Sowel's `ownUse`): not bound when another
    /// equipment reads it, for the same consumption would count twice.
    pub own_use: bool,
}

/// Which part of a device one equipment takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The whole device.
    Device,
    /// The whole device, but one output alone of a relay that has several (decision D148).
    Output,
    /// One channel (`candidates`).
    Channel,
}

/// What a type takes besides its roles, under the device's keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Besides {
    None,
    /// The `generic` readings.
    Readings,
    /// The `generic` readings and every order.
    All,
}

#[derive(Debug, Clone, Copy)]
pub struct Contract {
    pub kind: EquipmentType,
    pub source: Source,
    pub besides: Besides,
    pub roles: &'static [Role],
}

const fn role(
    role: &'static str,
    data: &'static [&'static str],
    orders: &'static [&'static str],
) -> Role {
    Role {
        role,
        data,
        orders,
        keys: &[],
        own_key: false,
        own_use: false,
    }
}

/// A role a vendor's key says, on a device that gives it no category.
const fn keyed(name: &'static str, keys: &'static [&'static str]) -> Role {
    Role {
        keys,
        ..role(name, &[], &[])
    }
}

const fn reading(name: &'static str, data: &'static [&'static str]) -> Role {
    Role {
        own_key: true,
        ..role(name, data, &[])
    }
}

const fn contract(
    kind: EquipmentType,
    source: Source,
    besides: Besides,
    roles: &'static [Role],
) -> Contract {
    Contract {
        kind,
        source,
        besides,
        roles,
    }
}

const ON_OFF: Role = Role {
    keys: &["state"],
    ..role("state", &["on_off_state"], &["toggle_power"])
};
const BRIGHTNESS: Role = role("brightness", &["light_brightness"], &["set_brightness"]);
const POSITION: Role = role("position", &["shutter_position"], &["set_shutter_position"]);
const MOVE: Role = role("state", &[], &["shutter_move"]);
const BATTERY: Role = role("battery", &["battery"], &[]);
const POWER: Role = reading("power", &["power"]);
const ENERGY: Role = reading("energy", &["energy"]);
/// The same on a type whose job is not to measure: a lamp, a pump.
const OWN_POWER: Role = Role {
    own_use: true,
    ..POWER
};
const OWN_ENERGY: Role = Role {
    own_use: true,
    ..ENERGY
};
/// The battery of a device whose type did not bind it: under the device's own key.
const DEVICE_BATTERY: Role = reading("battery", &["battery"]);
/// The meters whose page draws the mains' voltage and current.
const HOUSE_METER: &[Role] = &[
    POWER,
    ENERGY,
    reading("voltage", &["voltage"]),
    reading("current", &["current"]),
];

/// The contracts, in the order the equipment form lists the types.
pub const CONTRACTS: [Contract; 21] = [
    contract(
        LightOnoff,
        Source::Channel,
        Besides::None,
        &[ON_OFF, OWN_POWER, OWN_ENERGY],
    ),
    contract(
        LightDimmable,
        Source::Channel,
        Besides::None,
        &[ON_OFF, BRIGHTNESS, OWN_POWER, OWN_ENERGY],
    ),
    contract(
        LightColor,
        Source::Channel,
        Besides::None,
        &[
            ON_OFF,
            BRIGHTNESS,
            role("color", &["light_color"], &["set_color"]),
            role("color_temp", &["light_color_temp"], &["set_color_temp"]),
            OWN_POWER,
            OWN_ENERGY,
        ],
    ),
    contract(
        Shutter,
        Source::Channel,
        Besides::None,
        &[MOVE, POSITION, DEVICE_BATTERY],
    ),
    contract(
        Sensor,
        Source::Device,
        Besides::None,
        &[
            reading("temperature", &["temperature"]),
            reading("humidity", &["humidity"]),
            reading("pressure", &["pressure"]),
            reading("illuminance", &["luminosity"]),
            reading("co2", &["co2"]),
            reading("voc", &["voc"]),
            reading("noise", &["noise"]),
            reading("occupancy", &["motion"]),
            reading("contact", &["contact_door", "contact_window"]),
            reading("water_leak", &["water_leak"]),
            reading("smoke", &["smoke"]),
            BATTERY,
        ],
    ),
    contract(
        Switch,
        Source::Channel,
        Besides::None,
        &[ON_OFF, POWER, ENERGY],
    ),
    contract(
        Thermostat,
        Source::Device,
        Besides::All,
        &[
            role("setpoint", &["setpoint"], &["set_setpoint"]),
            role("temperature", &["temperature"], &[]),
            role("outsideTemperature", &["temperature_outdoor"], &[]),
            // From a thermostat device alone (`propose::plan`), never from a plug's relay.
            role("state", &["on_off_state"], &[]),
            role("power", &["power"], &["toggle_power"]),
            role(
                "operationMode",
                &["operation_mode"],
                &["set_operation_mode"],
            ),
            reading("humidity", &["humidity"]),
            OWN_ENERGY,
            DEVICE_BATTERY,
        ],
    ),
    contract(
        Button,
        Source::Device,
        Besides::None,
        &[reading("action", &["action"]), BATTERY],
    ),
    contract(
        WaterHeater,
        Source::Output,
        Besides::None,
        &[
            ON_OFF,
            role("water_temperature", &["temperature"], &[]),
            POWER,
            ENERGY,
        ],
    ),
    contract(
        Heater,
        Source::Output,
        Besides::Readings,
        &[ON_OFF, OWN_POWER, OWN_ENERGY],
    ),
    contract(
        WaterValve,
        Source::Output,
        Besides::Readings,
        &[
            ON_OFF,
            BATTERY,
            OWN_POWER,
            OWN_ENERGY,
            // No device of the box gives these keys yet.
            keyed("status", &["current_device_status"]),
            keyed("duration", &["irrigation_duration"]),
            keyed("interval", &["irrigation_interval"]),
            keyed("capacity", &["irrigation_capacity"]),
            keyed("cycles", &["total_number"]),
            keyed("autoCloseOnShortage", &["auto_close_when_water_shortage"]),
        ],
    ),
    contract(EnergyMeter, Source::Device, Besides::None, &[POWER, ENERGY]),
    contract(MainEnergyMeter, Source::Device, Besides::None, HOUSE_METER),
    contract(
        EnergyProductionMeter,
        Source::Device,
        Besides::None,
        HOUSE_METER,
    ),
    contract(
        Appliance,
        Source::Device,
        Besides::Readings,
        &[POWER, ENERGY],
    ),
    contract(
        Awning,
        Source::Channel,
        Besides::None,
        &[MOVE, POSITION, DEVICE_BATTERY],
    ),
    // The end state of a door is a word: `generic`, or Sowel's `opening_state`.
    contract(
        Door,
        Source::Channel,
        Besides::None,
        &[
            role("state", &["generic", "opening_state"], &["shutter_move"]),
            POSITION,
        ],
    ),
    contract(
        Gate,
        Source::Channel,
        Besides::None,
        &[
            Role {
                keys: &["R1", "R2", "R3", "R4", "command", "gate_trigger"],
                ..role("command", &[], &["gate_trigger", "toggle_power"])
            },
            reading("contact", &["contact_door"]),
        ],
    ),
    contract(
        PoolPump,
        Source::Channel,
        Besides::None,
        &[ON_OFF, OWN_POWER, OWN_ENERGY],
    ),
    // On the box a pool cover is a shutter device: its orders are a shutter's.
    contract(PoolCover, Source::Channel, Besides::None, &[MOVE, POSITION]),
    // The device's first two on/off orders, by key (`rules::vmc_roles`): no category tells them apart.
    contract(
        Vmc,
        Source::Channel,
        Besides::None,
        &[
            role("low", &[], &[]),
            role("high", &[], &[]),
            OWN_POWER,
            OWN_ENERGY,
        ],
    ),
];

/// The contract of a type, `None` for the ten the box has no rules for.
pub fn of(kind: EquipmentType) -> Option<&'static Contract> {
    CONTRACTS.iter().find(|c| c.kind == kind)
}

/// The alias a category gives on a type whose contract does not have it: what the "Add" dialog
/// suggests, and the orders a thermostat takes beside its own.
pub const USUAL_NAMES: [(&str, &str); 13] = [
    ("on_off_state", "state"),
    ("toggle_power", "state"),
    ("shutter_move", "state"),
    ("shutter_position", "position"),
    ("set_shutter_position", "position"),
    ("light_brightness", "brightness"),
    ("set_brightness", "brightness"),
    ("light_color_temp", "color_temp"),
    ("set_color_temp", "color_temp"),
    ("light_color", "color"),
    ("set_color", "color"),
    ("setpoint", "setpoint"),
    ("set_setpoint", "setpoint"),
];
