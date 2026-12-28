//! What a temperature or a humidity measures (Sowel's spec 245, `src/shared/measure-categories.ts`
//! and `inferDataBindingCategory`). `temperature` and `humidity` mean one thing: the air inside a
//! room. The category of a data binding is worked out on each read, from the owner's choice, the
//! equipment's type and the device's data; the device data's stored category is never rewritten.

use super::{EquipmentType, MAX_BINDINGS};

/// Every category an owner may choose: the temperatures, then the humidities, each family's first
/// being the room's air. A choice is stored as its place here plus one.
const CATEGORIES: [&str; 10] = [
    "temperature",
    "temperature_outdoor",
    "temperature_water",
    "temperature_soil",
    "temperature_device",
    "temperature_other",
    "humidity",
    "humidity_outdoor",
    "humidity_soil",
    "humidity_other",
];
const FIRST_HUMIDITY: usize = 6;

/// The categories an owner may choose between for a reading of this one; `None` when its meaning
/// is not theirs to change (a power, a pool's water).
pub fn choices(category: &str) -> Option<&'static [&'static str]> {
    let (temperatures, humidities) = CATEGORIES.split_at(FIRST_HUMIDITY);
    [temperatures, humidities]
        .into_iter()
        .find(|family| family.contains(&category))
}

/// The category without the owner's choice: the device data's, corrected by its key, then by
/// Sowel's rules: a `temperature` bound as `setpoint` is a setpoint on every type, and on a water
/// heater, a pool heat pump or an EV charger it is what that equipment measures.
pub fn default_category<'a>(
    kind: EquipmentType,
    alias: &str,
    key: &str,
    declared: &'a str,
) -> &'a str {
    let category: &'a str = match (key, declared) {
        ("device_temperature", "temperature") => "temperature_device",
        ("soil_temperature", "temperature") => "temperature_soil",
        ("soil_moisture", "humidity") => "humidity_soil",
        _ => declared,
    };
    match category {
        "temperature" if alias == "setpoint" => "setpoint",
        "temperature" if kind == EquipmentType::WaterHeater => "temperature_water",
        "temperature" if kind == EquipmentType::PoolHeatPump => "temperature_water",
        "temperature" if kind == EquipmentType::EvCharger => "temperature_device",
        _ => category,
    }
}

/// The owner's choices of one equipment, 4 bits for each data binding's place: 0 is no choice.
/// Kept in the equipment's padding rather than in the binding, which would grow by a whole word.
/// Whoever removes a data binding moves the places with it (`StoredEquipment`'s
/// `retain_data_bindings`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Choices(u32);

const _: () = assert!(MAX_BINDINGS * 4 <= u32::BITS as usize);

impl Choices {
    pub(crate) fn get(self, place: usize) -> Option<&'static str> {
        if place >= MAX_BINDINGS {
            return None;
        }
        let code = (self.0 >> (place * 4)) & 0xF;
        CATEGORIES.get((code as usize).checked_sub(1)?).copied()
    }

    /// Sets or clears the choice at `place`; a name that is no choosable category clears it.
    pub(crate) fn set(&mut self, place: usize, category: Option<&str>) {
        if place >= MAX_BINDINGS {
            return;
        }
        let code = category
            .and_then(|c| CATEGORIES.iter().position(|known| *known == c))
            .map_or(0, |i| i as u32 + 1);
        self.0 = (self.0 & !(0xF << (place * 4))) | (code << (place * 4));
    }
}
