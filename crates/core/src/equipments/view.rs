//! An equipment with its details (Sowel's `EquipmentWithDetails`, T:663): its bindings with the
//! value of the device data behind them (`DataBindingWithValue` T:583, `OrderBindingWithDetails`
//! T:613), and its status. Serialised straight from the devices, no copy.

use std::collections::HashMap;

use serde::{Serialize, Serializer};

use super::status::{self, EquipmentStatus, Reading, StatusReason};
use super::{DataBinding, Equipment, EquipmentType, OrderBinding, StoredEquipment, light_modules};
use crate::devices::{
    Device, DeviceData, DeviceOrder, DeviceStatus, Devices, Id, ValueType, format_iso, iso_option,
};

/// The device and the data behind a binding (`None` when the data is gone: the binding is then
/// dropped by `Home`, so it is seen only between two steps of a change).
pub(crate) fn resolve<'a>(
    devices: &'a Devices,
    binding: &DataBinding,
) -> Option<(&'a Device, &'a DeviceData)> {
    devices.data_of(&binding.device_data_id)
}

/// Every data of every device by id, built once (at most 64 devices x 8 data), so that finding
/// the data behind a binding is a hash lookup, not a walk through all the devices.
pub(crate) struct Index<'a>(HashMap<Id, (&'a Device, &'a DeviceData)>);

impl<'a> Index<'a> {
    pub(crate) fn new(devices: &'a Devices) -> Self {
        // Sized once: a table that grows by doubling holds the old and the new one at the same
        // time (about 17 KB more at the worst case's 64 x 8 data).
        let count = devices.list().iter().map(|item| item.data.len()).sum();
        let mut map = HashMap::with_capacity(count);
        map.extend(
            devices
                .list()
                .iter()
                .flat_map(|item| item.data.iter().map(move |d| (d.id, (&item.device, d)))),
        );
        Index(map)
    }

    pub(crate) fn resolve(&self, binding: &DataBinding) -> Option<(&'a Device, &'a DeviceData)> {
        self.0.get(&binding.device_data_id).copied()
    }
}

/// The readings of an equipment's data bindings, as the status sees them.
fn readings<'a>(
    find: impl Fn(&DataBinding) -> Option<(&'a Device, &'a DeviceData)>,
    item: &'a StoredEquipment,
) -> Vec<Reading<'a>> {
    item.data_bindings
        .iter()
        .filter_map(|binding| {
            let (device, data) = find(binding)?;
            Some(Reading {
                device,
                alias: &binding.alias,
                category: item.category_of(binding, data),
                value_type: data.value_type,
                last_updated: data.last_updated,
            })
        })
        .collect()
}

/// The status of an equipment, and why when it is not `online`.
pub fn status_of(
    devices: &Devices,
    item: &StoredEquipment,
    now: u64,
) -> (EquipmentStatus, Option<StatusReason>) {
    status::derive(
        &readings(|binding| resolve(devices, binding), item),
        item.equipment.kind,
        now,
    )
}

/// The same with an index built by the caller (once for many equipments, as the aggregation
/// does; one equipment alone looks its few bindings up directly).
pub(crate) fn status_with(
    index: &Index<'_>,
    item: &StoredEquipment,
    now: u64,
) -> (EquipmentStatus, Option<StatusReason>) {
    status::derive(
        &readings(|binding| index.resolve(binding), item),
        item.equipment.kind,
        now,
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DataValue<'a> {
    equipment_id: Id,
    #[serde(flatten)]
    binding: &'a DataBinding,
    device_id: Id,
    device_name: &'a str,
    key: &'a str,
    #[serde(rename = "type")]
    value_type: ValueType,
    category: &'a str,
    /// Sowel's `defaultCategory`: there only when the owner chose another.
    #[serde(skip_serializing_if = "Option::is_none")]
    default_category: Option<&'a str>,
    value: &'a serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<&'a str>,
    #[serde(with = "iso_option")]
    last_updated: Option<u64>,
    #[serde(with = "iso_option")]
    last_changed: Option<u64>,
    stale: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrderValue<'a> {
    equipment_id: Id,
    #[serde(flatten)]
    binding: &'a OrderBinding,
    device_id: Id,
    device_name: &'a str,
    key: &'a str,
    #[serde(rename = "type")]
    value_type: ValueType,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<i64>,
    /// Sowel's `ofPlug`: the relay of the plug that meters this light (spec 122), absent
    /// otherwise.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    of_plug: bool,
}

/// The gate's state (Sowel's `deriveGateState`), from every `contact_door` binding (`true` is
/// closed, `false` is open): `open` when one of them is open, `closed` only when all of them say
/// closed, else `unknown` (no contact, or one that says nothing and none open); always
/// `unknown` while a press is pending (`pending`). A contact whose device is offline says
/// nothing, whatever its last value (Solite, unlike Sowel).
pub fn gate_state(devices: &Devices, item: &StoredEquipment, pending: bool) -> &'static str {
    if pending {
        return "unknown";
    }
    let (mut closed, mut silent) = (false, false);
    for (device, data) in item
        .data_bindings
        .iter()
        .filter_map(|binding| resolve(devices, binding))
        .filter(|(_, data)| data.category == "contact_door")
    {
        match data
            .value
            .as_bool()
            .filter(|_| device.status != DeviceStatus::Offline)
        {
            Some(false) => return "open",
            Some(true) => closed = true,
            None => silent = true,
        }
    }
    if closed && !silent {
        "closed"
    } else {
        "unknown"
    }
}

/// The pool cover's state (Sowel's `deriveCoverState`), from the first `shutter_position`
/// binding: `CLOSED` at 5 or less, `OPEN` at 95 or more, `PARTIAL` between, `None` with no
/// numeric position (as Sowel's `Number(value)`: a numeric string counts, a boolean is 0 or 1 and
/// an empty string is 0, so `CLOSED`).
pub fn cover_state(devices: &Devices, item: &StoredEquipment) -> Option<&'static str> {
    let (_, data) = item
        .data_bindings
        .iter()
        .filter_map(|binding| resolve(devices, binding))
        .find(|(_, data)| data.category == "shutter_position")?;
    let position = match &data.value {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(text) if text.trim().is_empty() => Some(0.0),
        serde_json::Value::String(text) => text.trim().parse::<f64>().ok(),
        serde_json::Value::Bool(flag) => Some(f64::from(u8::from(*flag))),
        _ => None,
    }
    .filter(|p| p.is_finite())?;
    Some(if position <= 5.0 {
        "CLOSED"
    } else if position >= 95.0 {
        "OPEN"
    } else {
        "PARTIAL"
    })
}

/// A virtual data binding (Sowel's `buildGateStateBinding`, `buildCoverStateBinding`): derived on
/// read, never stored. Its own struct: Solite's `ValueType` has no enum and its ids are
/// UUIDs, these two are empty strings.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VirtualValue {
    id: String,
    equipment_id: Id,
    device_data_id: &'static str,
    alias: &'static str,
    device_id: &'static str,
    device_name: &'static str,
    key: &'static str,
    #[serde(rename = "type")]
    value_type: &'static str,
    category: &'static str,
    value: Option<&'static str>,
    last_updated: String,
    last_changed: String,
    stale: bool,
}

impl VirtualValue {
    fn new(
        equipment: Id,
        name: &'static str,
        alias: &'static str,
        value: Option<&'static str>,
        now: u64,
    ) -> VirtualValue {
        VirtualValue {
            id: format!("virtual:{name}:{equipment}"),
            equipment_id: equipment,
            device_data_id: "",
            alias,
            device_id: "",
            device_name: "",
            key: name,
            value_type: "enum",
            // Sowel's one name for the state of a thing that opens (spec 128).
            category: "opening_state",
            value,
            last_updated: format_iso(now),
            last_changed: format_iso(now),
            stale: false,
        }
    }
}

/// One entry of `dataBindings`: the virtual binding (first) or a real one.
#[derive(Serialize)]
#[serde(untagged)]
enum Entry<'a> {
    Virtual(VirtualValue),
    Real(DataValue<'a>),
}

struct DataList<'a> {
    devices: &'a Devices,
    item: &'a StoredEquipment,
    now: u64,
    /// A press on the gate has not been followed by a reading yet.
    pending: bool,
}

impl Serialize for DataList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let equipment = self.item.equipment.id;
        let virtual_binding = match self.item.equipment.kind {
            EquipmentType::Gate => Some(VirtualValue::new(
                equipment,
                "gate_state",
                "state",
                Some(gate_state(self.devices, self.item, self.pending)),
                self.now,
            )),
            EquipmentType::PoolCover => Some(VirtualValue::new(
                equipment,
                "cover_state",
                "cover_state",
                cover_state(self.devices, self.item),
                self.now,
            )),
            _ => None,
        };
        let real = self.item.data_bindings.iter().filter_map(|binding| {
            let (device, data) = resolve(self.devices, binding)?;
            let category = self.item.category_of(binding, data);
            Some(Entry::Real(DataValue {
                equipment_id: self.item.equipment.id,
                binding,
                device_id: device.id,
                device_name: &device.name,
                key: &data.key,
                value_type: data.value_type,
                category,
                default_category: self
                    .item
                    .choice(binding, data)
                    .map(|_| self.item.default_category(binding, data)),
                value: &data.value,
                unit: data.unit.as_deref(),
                last_updated: data.last_updated,
                last_changed: data.last_changed,
                stale: status::is_stale(
                    category,
                    data.value_type,
                    data.last_updated,
                    self.now,
                    self.item.equipment.kind,
                ),
            }))
        });
        serializer.collect_seq(virtual_binding.map(Entry::Virtual).into_iter().chain(real))
    }
}

struct OrderList<'a> {
    devices: &'a Devices,
    item: &'a StoredEquipment,
}

impl Serialize for OrderList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.item.order_bindings.iter().filter_map(|binding| {
            let (device, order): (&Device, &DeviceOrder) =
                self.devices.order_of(&binding.device_order_id)?;
            Some(OrderValue {
                equipment_id: self.item.equipment.id,
                binding,
                device_id: device.id,
                device_name: &device.name,
                key: &order.key,
                value_type: order.value_type,
                category: order.category.as_deref(),
                min: order.min,
                max: order.max,
                of_plug: light_modules::of_plug(self.devices, self.item, binding),
            })
        }))
    }
}

/// Sowel's `ComputedDataEntry` (`src/shared/types.ts`): a value computed from an equipment's data,
/// here the energy counters of a tracked meter (spec 096).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputedDataEntry {
    pub alias: &'static str,
    pub value: u64,
    pub unit: &'static str,
    pub category: &'static str,
    /// ISO 8601, `null` while the clock is not set.
    pub last_updated: Option<String>,
}

/// Sowel's `EquipmentWithDetails`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details<'a> {
    #[serde(flatten)]
    equipment: &'a Equipment,
    data_bindings: DataList<'a>,
    order_bindings: OrderList<'a>,
    status: EquipmentStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    status_reason: Option<StatusReason>,
    /// Sowel's `computedData`: the counters of a tracked energy meter, omitted otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    computed_data: Option<Vec<ComputedDataEntry>>,
}

/// An equipment with its details, as of `now`; `gate_pending` is the home's gates with a press
/// not yet followed by a reading (it gives the gate's virtual `state`); `computed` is the
/// equipment's `computedData` (`Home::computed_data`).
pub fn details<'a>(
    devices: &'a Devices,
    item: &'a StoredEquipment,
    now: u64,
    gate_pending: &[Id],
    computed: Option<Vec<ComputedDataEntry>>,
) -> Details<'a> {
    let pending = gate_pending.contains(&item.equipment.id);
    let (status, status_reason) = status_of(devices, item, now);
    Details {
        equipment: &item.equipment,
        data_bindings: DataList {
            devices,
            item,
            now,
            pending,
        },
        order_bindings: OrderList { devices, item },
        status,
        status_reason,
        computed_data: computed,
    }
}
