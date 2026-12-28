// Ported from Sowel's `src/shared/binding-candidates.ts` and `thermostat-contract.ts` (Sowel
// commit 5da84dc1), for the types that have Sowel's binding rules and a candidate path (specs 019
// and 027); the water heater, the heater and the water valve (spec 084) are key-driven
// (`bindingUtils.ts`) and have candidates only for a device with several on/off outputs, one per
// output (`ONE_OUTPUT_TYPES`, decision D148); the three energy meters and the
// appliance (spec 091) have Sowel's single "all" candidate, and are key-driven in the plan. Cut:
// every type but `light_onoff`, `light_dimmable`, `light_color`, `switch` and `shutter`; the
// metering attach of a single-channel switch; the
// `shutter_*` key convention (no Solite device has it: only Sowel's category fallback stays); the
// solar rules, and the LoRa `RS*` reed rows and `contact_window` rows of the gate (spec 091 adds
// the awning, the door, the gate, the pool pump and the pool cover: the pump as `light_onoff`; the
// awning, the door and the pool cover as `shutter`, the door with its end-state word; spec 094 brings
// the VMC back: one candidate for all the on/off channels of a device). Structural
// input types, as in Sowel. The core ports this module (`equipments/candidates.rs`, spec 123); the
// examples of `crates/core/tests/fixtures/binding-plans.json` hold the two together.
import type { DataCategory, DataType, EquipmentType, OrderCategory } from "../types";

/** Structural subset of a device data this module needs. */
export interface CandidateData {
  key: string;
  category: DataCategory;
  type?: DataType;
  enumValues?: string[] | null;
}

/** Structural subset of a device order this module needs. */
export interface CandidateOrder {
  key: string;
  type: DataType;
  category?: OrderCategory | null;
  enumValues?: string[] | null;
}

/** One functional channel of a device: the data and orders that make one equipment's bindings. */
export interface BindingCandidate {
  id: string;
  label: string;
  dataKeys: string[];
  orderKeys: string[];
}

/** Words only a door's end-state reading speaks; never commands (Sowel's spec 190). */
const DOOR_END_STATE_WORDS = new Set(["CLOSED", "OPENING", "CLOSING", "FAULT"]);

/**
 * Sowel's spec 190: whether a reading is a door's end state (OPEN / CLOSED / OPENING / CLOSING /
 * FAULT). Its enum speaks one of the words a command never uses; or, when it declares no enum, it
 * carries the move order's own key.
 */
export function isDoorEndStateData(data: CandidateData, moveOrderKeys: readonly string[]): boolean {
  if (data.category === "shutter_position") return false;
  if (data.enumValues && data.enumValues.length > 0) {
    return data.enumValues.some(
      (v) => typeof v === "string" && DOOR_END_STATE_WORDS.has(v.toUpperCase()),
    );
  }
  return moveOrderKeys.includes(data.key);
}

/** The types whose compatibility and binding follow the candidates (Sowel's list, cut to the ones the box serves). */
export const CANDIDATE_BASED_TYPES: ReadonlySet<EquipmentType> = new Set<EquipmentType>([
  "light_onoff",
  "light_dimmable",
  "light_color",
  "switch",
  "shutter",
  "pool_pump",
  "awning",
  "door",
  "pool_cover",
  "gate",
  "vmc",
]);

/**
 * The key-driven types that bind one output of a multi-output relay (decision D148): their
 * candidates are its on/off channels, as a switch's. A device with one channel or none has no
 * candidate, and fits them by its data, not by its channels.
 */
export const ONE_OUTPUT_TYPES: ReadonlySet<EquipmentType> = new Set<EquipmentType>([
  "heater",
  "water_heater",
  "water_valve",
]);

/** One candidate per on/off command channel, with the data of the same key. */
function onOffChannels(
  deviceData: readonly CandidateData[],
  deviceOrders: readonly CandidateOrder[],
): BindingCandidate[] {
  return deviceOrders.filter(isOnOffOrder).map((o) => ({
    id: o.key,
    label: o.key,
    dataKeys: deviceData.some((d) => d.key === o.key) ? [o.key] : [],
    orderKeys: [o.key],
  }));
}

const ONOFF_TOKENS = new Set(["ON", "OFF", "TOGGLE"]);
const POWER_TOGGLE_CATEGORIES = new Set<OrderCategory>(["light_toggle", "toggle_power"]);

function isOnOffEnum(order: CandidateOrder): boolean {
  if (order.type !== "enum") return false;
  if (!order.enumValues || order.enumValues.length === 0) return false;
  return order.enumValues.every((v) => typeof v === "string" && ONOFF_TOKENS.has(v.toUpperCase()));
}

/**
 * True for an on/off command channel: an ON/OFF enum order, or a boolean order of category
 * `light_toggle` or `toggle_power` (Zigbee2MQTT's relay `state`). A boolean order of another
 * category (a configuration toggle) is not one.
 */
export function isOnOffOrder(order: CandidateOrder): boolean {
  if (isOnOffEnum(order)) return true;
  return (
    order.type === "boolean" && !!order.category && POWER_TOGGLE_CATEGORIES.has(order.category)
  );
}

/** An order that can trigger a gate (Sowel's `isGateTriggerOrder`): an on/off channel, `R1`..`R4`, `command`, `gate_trigger`. */
function isGateTriggerOrder(order: CandidateOrder): boolean {
  if (isOnOffOrder(order)) return true;
  if (/^R[1-4]$/.test(order.key)) return true;
  if (order.key === "command" || order.key === "gate_trigger") return true;
  return order.category === "gate_trigger";
}

/**
 * The candidates of a device for an equipment type: empty for a type that is neither
 * candidate-based nor a one-output type on a device with several channels.
 */
export function computeBindingCandidates(
  equipmentType: EquipmentType,
  deviceData: readonly CandidateData[],
  deviceOrders: readonly CandidateOrder[],
): BindingCandidate[] {
  switch (equipmentType) {
    case "switch":
    case "pool_pump":
    case "light_onoff":
      return onOffChannels(deviceData, deviceOrders);
    case "heater":
    case "water_heater":
    case "water_valve": {
      const channels = onOffChannels(deviceData, deviceOrders);
      return channels.length > 1 ? channels : [];
    }
    case "light_dimmable":
    case "light_color": {
      // An on/off order, with the brightness orders and the data of the same keys attached and,
      // for a colour light, the colour temperature and colour orders (Sowel's rule).
      const candidates: BindingCandidate[] = [];
      const brightnessOrders = deviceOrders.filter((o) => o.key.includes("brightness"));
      const colorTempOrders = deviceOrders.filter(
        (o) => o.key.includes("color_temp") || o.key.includes("color_temperature"),
      );
      const colorOrders = deviceOrders.filter(
        (o) => o.key === "color" || (o.key.includes("color_") && !colorTempOrders.includes(o)),
      );
      for (const o of deviceOrders) {
        if (!isOnOffOrder(o)) continue;
        const dataKeys: string[] = [];
        const orderKeys = [o.key];
        const matchingData = deviceData.find((d) => d.key === o.key);
        if (matchingData) dataKeys.push(matchingData.key);
        for (const b of brightnessOrders) {
          orderKeys.push(b.key);
          const bd = deviceData.find((d) => d.key === b.key);
          if (bd) dataKeys.push(bd.key);
        }
        if (equipmentType === "light_color") {
          for (const ct of colorTempOrders) orderKeys.push(ct.key);
          for (const c of colorOrders) orderKeys.push(c.key);
        }
        candidates.push({ id: o.key, label: o.key, dataKeys, orderKeys });
      }
      return candidates;
    }
    case "vmc": {
      // Sowel's spec 153: one candidate for all the on/off channels of the device (a two-output
      // relay is one ventilation), the first two by key, without case (`localeCompare`).
      const onOff = deviceOrders
        .filter((o) => isOnOffOrder(o))
        .slice()
        .sort((a, b) => a.key.localeCompare(b.key));
      if (onOff.length === 0) return [];
      const orderKeys = onOff.slice(0, 2).map((o) => o.key);
      const dataKeys = orderKeys
        .map((k) => deviceData.find((d) => d.key === k)?.key)
        .filter((k): k is string => k !== undefined);
      return [{ id: "vmc", label: "Ventilation", dataKeys, orderKeys }];
    }
    case "pool_cover":
    case "awning":
    case "door":
    case "shutter": {
      // Sowel's category fallback: one channel, whatever the keys are called.
      const dataKeys = deviceData
        .filter((d) => d.category === "shutter_position")
        .map((d) => d.key);
      const orderKeys = deviceOrders
        .filter((o) => o.category === "set_shutter_position" || o.category === "shutter_move")
        .map((o) => o.key);
      if (orderKeys.length === 0) return [];
      // Sowel's spec 190: a door also binds its end-state word, which no key convention names (one
      // channel here, so the word belongs to it).
      if (equipmentType === "door") {
        for (const d of deviceData) {
          if (!dataKeys.includes(d.key) && isDoorEndStateData(d, orderKeys)) dataKeys.push(d.key);
        }
      }
      return [{ id: "shutter1", label: "Shutter", dataKeys, orderKeys }];
    }
    case "gate": {
      // Sowel's spec 150: one candidate per trigger-like order (on/off channel, `R1`..`R4`,
      // `command`, `gate_trigger`), with the device's contact data; the relay's own state is not
      // bound (the gate's state is a virtual binding, and a `light_state` would count as a light).
      // A contact-only device gets a contact candidate.
      const feedback = deviceData.filter((d) => d.category === "contact_door").map((d) => d.key);
      const candidates: BindingCandidate[] = [];
      for (const o of deviceOrders) {
        if (!isGateTriggerOrder(o)) continue;
        candidates.push({ id: o.key, label: o.key, dataKeys: [...feedback], orderKeys: [o.key] });
      }
      if (candidates.length === 0 && feedback.length > 0) {
        candidates.push({
          id: "contact",
          label: "Contact sensor",
          dataKeys: feedback,
          orderKeys: [],
        });
      }
      return candidates;
    }
    case "energy_meter":
    case "main_energy_meter":
    case "energy_production_meter":
    case "appliance": {
      // Multi-value equipment (Sowel's rule): one candidate that groups everything; the
      // key-driven rules of the plan then keep what the type may bind.
      if (deviceData.length === 0 && deviceOrders.length === 0) return [];
      return [
        {
          id: "all",
          label: "All data/orders",
          dataKeys: deviceData.map((d) => d.key),
          orderKeys: deviceOrders.map((o) => o.key),
        },
      ];
    }
    default:
      return [];
  }
}

/** A thermostat's boolean run state is bound under this alias (Sowel's `THERMOSTAT_STATE_ALIAS`). */
export const THERMOSTAT_STATE_ALIAS = "state";

/** Sowel's thermostat identity: a `setpoint` data or a `set_setpoint` order. */
export function isThermostatDevice(
  data: readonly { category?: string | null }[],
  orders: readonly { category?: string | null }[],
): boolean {
  return (
    data.some((d) => d.category === "setpoint") || orders.some((o) => o.category === "set_setpoint")
  );
}
