// Subset of Sowel ui/src/components/equipments/bindingUtils.ts (Sowel commit 5da84dc1, UI 1.87.0):
// `findOrderByCategory`, `findMainOnOffOrder`, `relayStateOn` and `allSupportStop` (Sowel's lib/binding-utils.ts), copied unchanged with the
// minimal binding types they take; and, for the twenty-one types that have Sowel's binding rules (specs
// 019, 027, 084 and 094), the binding plan: `RELEVANT_DATA`, `RELEVANT_ORDERS`, `BIND_ALL_ORDER_TYPES`,
// `STANDARD_ALIASES`, `ORDER_CATEGORY_ALIASES`, `DATA_CATEGORY_ALIASES`, `TYPE_CATEGORY_ALIASES`
// (the entries of those types), `resolveAlias`, `isRelevantData`, `isRelevantOrder`, `uniqueAlias` and
// `computeBindingPlan` (candidate path for lights, switches, shutters, awnings, doors, gates, pool
// pumps, pool covers and ventilations, legacy path for the rest). The water heater, the heater and the water valve are key-driven (the legacy path), as the
// core's `rules.rs` carries them (spec 084), and bind one output of a multi-output relay (decision
// D148), a water heater without the module's other readings (D155). The core plans the proposals of
// a device by the same rules (`propose.rs`); `crates/core/tests/fixtures/binding-plans.json` holds
// the two together (spec 123). Changes: no contract, historize or skip
// options (spec 094 adds the ventilation's roles `low` and `high`, Sowel's `vmcAlias`; spec 091 adds the door's end-state word aliased `state`, the gate's `command` aliases and
// the pool aliases); the heater's `pilot_wire_mode` data, `set_pilot_wire_mode` order category and
// `HEATER_CATEGORY_ALIASES` are not ported (a named deviation, no device produces them); the plan keeps at most 8 data
// and 8 order bindings and aliases of at most 32 characters (the API's bounds); `applyBindingPlan`
// stops at the first refusal and throws it (Sowel's carries on). Spec 030, the equipment page:
// `computeMissingBindings` (Sowel's name; the plan of the bound devices minus what is bound, aliases
// unique against the bound ones, the 8 per kind counting the bound ones), `fetchDevices` and
// `removeAllBindings` (which stops at the first refusal, as `applyBindingPlan`). The rest of
// Sowel's file (the EV contracts) is not used by Solite's screens.
import { isBooleanActive, isBooleanKnown } from "./sensorUtils";
import type {
  DataBindingWithValue,
  DataCategory,
  EquipmentType,
  OrderBindingWithDetails,
  OrderCategory,
} from "../../types";
import { getDevice, type DeviceWithData } from "../../api/devices";
import {
  addDataBinding,
  addOrderBinding,
  removeDataBinding,
  removeOrderBinding,
} from "../../api/equipments";
import {
  CANDIDATE_BASED_TYPES,
  ONE_OUTPUT_TYPES,
  THERMOSTAT_STATE_ALIAS,
  computeBindingCandidates,
  isDoorEndStateData,
} from "../../lib/binding-candidates";

interface MinimalOrderBinding {
  alias: string;
  category?: OrderCategory;
}

interface MinimalDataBinding {
  alias: string;
  category?: DataCategory;
}

/**
 * Find an order binding by category, with optional alias and regex fallbacks.
 *
 * Resolution order:
 *   1. First binding whose `category` is in `categories`.
 *   2. First binding whose `alias` is in `aliasFallbacks` (legacy
 *      compatibility for bindings that pre-date category typing).
 *   3. First binding whose `alias` matches any of `aliasPatterns` (e.g.
 *      `^shutter\d*_state$` for indexed channels).
 *
 * Always pass at least one category. The fallbacks are for migration —
 * once every plugin emits a category and every binding carries one,
 * fallbacks can be dropped.
 *
 * @example
 * const move = findOrderByCategory(
 *   eq.orderBindings,
 *   ["pool_cover_move", "shutter_move"],
 *   ["state"],
 *   [/^shutter\d*_state$/],
 * );
 * if (move) await onExecuteOrder(move.alias, "OPEN");
 */
export function findOrderByCategory<T extends MinimalOrderBinding>(
  bindings: readonly T[],
  categories: readonly OrderCategory[],
  aliasFallbacks?: readonly string[],
  aliasPatterns?: readonly RegExp[],
): T | undefined {
  const byCategory = bindings.find(
    (b) => b.category !== undefined && categories.includes(b.category),
  );
  if (byCategory) return byCategory;
  if (aliasFallbacks && aliasFallbacks.length > 0) {
    const byAlias = bindings.find((b) => aliasFallbacks.includes(b.alias));
    if (byAlias) return byAlias;
  }
  if (aliasPatterns && aliasPatterns.length > 0) {
    return bindings.find((b) => aliasPatterns.some((re) => re.test(b.alias)));
  }
  return undefined;
}

/**
 * Spec 152 — resolve the MAIN on/off command of a light/switch/water_heater,
 * mirroring exactly what `LightControl` binds to (category-first, then the loose
 * boolean/`state`-enum fallback), while never matching the dedicated solar
 * channel. Callers use it as the render gate for the main toggle so the gate and
 * the control resolve identically (no "gate hides a toggle LightControl would
 * still render" regression for legacy uncategorized bindings).
 */
export function findMainOnOffOrder<T extends MinimalOrderBinding & { type?: string }>(
  bindings: readonly T[],
): T | undefined {
  return (
    findOrderByCategory(bindings, ["light_toggle", "toggle_power"], ["state"]) ??
    bindings.find(
      (b) =>
        b.alias !== "solar" &&
        b.category !== "solar_toggle" &&
        (b.type === "boolean" || (b.alias === "state" && b.type === "enum")),
    )
  );
}

/**
 * A relay's reading: on, off, or `null` when it has none (never reported, or a word the box does
 * not know). An unknown relay is shown as a dash, never as off.
 */
export function relayValue(value: unknown): boolean | null {
  return isBooleanKnown("light_state", value) ? isBooleanActive("light_state", value) : null;
}

/**
 * Whether a relay-style equipment (light, heater, plug, valve, pump) is on: the
 * first binding with alias `state` or category `light_state`, read by
 * `relayValue`. The controls and the row's tile (spec 208) read it here, so they
 * never disagree. False when there is no such binding.
 */
export function relayStateOn(
  bindings: readonly (MinimalDataBinding & { value?: unknown })[],
): boolean {
  const state = bindings.find((b) => b.alias === "state" || b.category === "light_state");
  return relayValue(state?.value) === true;
}

/** The minimal shape `allSupportStop` needs. */
interface EquipmentLikeForStopCheck {
  orderBindings: readonly { alias: string; category?: string; enumValues?: string[] }[];
}

/**
 * Ported from Sowel ui/src/lib/binding-utils.ts (spec 069), unchanged: true unless at least one of
 * the given equipments' shutter move order signals "no real Stop" by omitting "STOP" from its
 * enumValues (some bridges cannot stop the motor mid-travel). The shutter's own control makes the
 * same check for its Stop button.
 */
export function allSupportStop(equipments: readonly EquipmentLikeForStopCheck[]): boolean {
  for (const eq of equipments) {
    const moveBinding =
      eq.orderBindings.find(
        (ob) => ob.category === "pool_cover_move" || ob.category === "shutter_move",
      ) ?? eq.orderBindings.find((ob) => ob.alias === "state" || /shutter\d*_state/.test(ob.alias));
    if (!moveBinding) continue; // no move order at all: irrelevant to Stop
    if (moveBinding.enumValues && !moveBinding.enumValues.some((v) => v.toUpperCase() === "STOP")) {
      return false;
    }
  }
  return true;
}

// ============================================================
// Binding plan (spec 019)
// ============================================================

/**
 * Whether a data binding is the virtual one of a gate or a pool cover (spec 091): no device behind
 * it (empty `deviceDataId`), served first in the list and built on read. It cannot be removed, and
 * it is no device's binding.
 */
export function isVirtualBinding(binding: { deviceDataId: string }): boolean {
  return binding.deviceDataId === "";
}

/** The data bindings a device holds: the list without the virtual one. */
export function deviceDataBindings<T extends { deviceDataId: string }>(
  bindings: readonly T[],
): T[] {
  return bindings.filter((b) => !isVirtualBinding(b));
}

/** The API's bound on the data bindings, and on the order bindings, of one equipment. */
export const MAX_BINDINGS = 8;
/** The API's bound on an alias (`Invalid alias` past it). */
export const MAX_ALIAS = 32;

/** Maps equipment types to relevant data categories for auto-binding. */
export const RELEVANT_DATA: Record<string, string[]> = {
  light_onoff: ["light_state"],
  light_dimmable: ["light_state", "light_brightness"],
  light_color: ["light_state", "light_brightness", "light_color", "light_color_temp"],
  shutter: ["shutter_position"],
  switch: ["light_state"],
  sensor: [
    "temperature",
    "humidity",
    "pressure",
    "luminosity",
    "co2",
    "voc",
    "noise",
    "motion",
    "contact_door",
    "contact_window",
    "water_leak",
    "smoke",
    "battery",
  ],
  button: ["action", "battery"],
  thermostat: [
    "temperature",
    "temperature_outdoor",
    "setpoint",
    "power",
    "operation_mode",
    "generic",
  ],
  water_heater: ["light_state", "temperature", "power", "energy"],
  heater: ["generic", "light_state"],
  water_valve: ["light_state", "battery", "generic"],
  // Spec 091: the meters read power and energy; the appliance a generic reading and its energy.
  energy_meter: ["energy", "power"],
  main_energy_meter: ["energy", "power"],
  energy_production_meter: ["energy", "power"],
  appliance: ["generic", "energy"],
  // Spec 091: an awning binds a position, a door a position or its end-state word (a generic
  // enum), a gate a generic reading or its contact, a pool pump its relay, a pool cover a position.
  awning: ["shutter_position"],
  door: ["shutter_position", "generic"],
  gate: ["generic", "contact_door"],
  pool_pump: ["light_state", "generic"],
  pool_cover: ["shutter_position", "position", "generic"],
};

/** Maps equipment types to relevant order keys for auto-binding. */
export const RELEVANT_ORDERS: Record<string, string[]> = {
  light_onoff: ["state", "on", "R1", "R2", "R3", "R4"],
  light_dimmable: ["state", "on", "brightness", "R1", "R2", "R3", "R4"],
  light_color: ["state", "on", "brightness", "color", "color_temp", "R1", "R2", "R3", "R4"],
  shutter: ["position", "state", "target_position"],
  switch: ["state", "on", "R1", "R2", "R3", "R4"],
  button: [],
  sensor: [],
  heater: ["state", "on", "R1", "R2", "R3", "R4"],
  water_heater: ["state", "on", "R1", "R2", "R3", "R4"],
  water_valve: [
    "state",
    "irrigation_duration",
    "irrigation_interval",
    "irrigation_capacity",
    "total_number",
    "auto_close_when_water_shortage",
  ],
  // Spec 091: the meters and the appliance are read only.
  energy_meter: [],
  main_energy_meter: [],
  energy_production_meter: [],
  appliance: [],
  awning: ["position", "state", "target_position"],
  door: ["position", "state", "target_position"],
  gate: ["R1", "R2", "R3", "R4", "command", "gate_trigger"],
  pool_pump: ["state", "on", "R1", "R2", "R3", "R4", "power1", "power2", "power3", "power4"],
  pool_cover: [
    "state",
    "position",
    "target_position",
    "shutter_state",
    "shutter_position",
    "shutter1_state",
    "shutter1_position",
    "shutter2_state",
    "shutter2_position",
  ],
};

/** Types that bind EVERY order their device exposes (Sowel's spec 177). */
const BIND_ALL_ORDER_TYPES: ReadonlySet<EquipmentType> = new Set<EquipmentType>(["thermostat"]);

/** Per-type key aliases (legacy relays and a thermostat's vendor keys). */
export const STANDARD_ALIASES: Record<string, Record<string, string>> = {
  thermostat: {
    targetTemperature: "setpoint",
    insideTemperature: "temperature",
  },
  light_onoff: { R1: "state", R2: "state", R3: "state", R4: "state" },
  light_dimmable: { R1: "state", R2: "state", R3: "state", R4: "state" },
  light_color: { R1: "state", R2: "state", R3: "state", R4: "state" },
  switch: { R1: "state", R2: "state", R3: "state", R4: "state" },
  heater: { R1: "state", R2: "state", R3: "state", R4: "state" },
  // A gate's trigger is its `command`: a blind single-button gate (`gate_trigger`) and the relay
  // keys resolve to it (a pool pump's `R1` keeps its key, as Sowel's).
  gate: { gate_trigger: "command", R1: "command", R2: "command", R3: "command", R4: "command" },
  water_valve: {
    current_device_status: "status",
    irrigation_duration: "duration",
    irrigation_interval: "interval",
    irrigation_capacity: "capacity",
    total_number: "cycles",
    auto_close_when_water_shortage: "autoCloseOnShortage",
  },
};

/** Order category to alias, plugin-agnostic. */
export const ORDER_CATEGORY_ALIASES: Record<string, string> = {
  light_toggle: "state",
  toggle_power: "state",
  valve_toggle: "state",
  shutter_move: "state",
  pool_pump_toggle: "state",
  pool_cover_move: "state",
  pool_cover_position: "position",
  gate_trigger: "command",
  set_shutter_position: "position",
  set_brightness: "brightness",
  set_color_temp: "color_temp",
  set_color: "color",
  set_setpoint: "setpoint",
  set_pool_temperature_setpoint: "setpoint",
};

/** Data category to alias, plugin-agnostic. */
export const DATA_CATEGORY_ALIASES: Record<string, string> = {
  light_state: "state",
  cover_state: "state",
  shutter_position: "position",
  light_brightness: "brightness",
  light_color_temp: "color_temp",
  light_color: "color",
  setpoint: "setpoint",
  pool_temperature_setpoint: "setpoint",
  pool_water_temperature: "temperature",
  battery: "battery",
};

/** Per-type category to alias overrides, applied before the global maps. */
export const TYPE_CATEGORY_ALIASES: Partial<Record<EquipmentType, Record<string, string>>> = {
  // Spec 084: on a water heater a `temperature` reading is the WATER temperature, and is named so.
  // Its category (`temperature_water`) is what keeps it out of the room's average.
  water_heater: { temperature: "water_temperature" },
  // Spec 091 (Sowel's spec 150): on a gate an on/off relay order is the gate command; this wins
  // over the global `state`.
  gate: { light_toggle: "command", toggle_power: "command" },
  thermostat: {
    toggle_power: "power",
    temperature: "temperature",
    temperature_outdoor: "outsideTemperature",
    operation_mode: "operationMode",
    set_operation_mode: "operationMode",
  },
};

/**
 * Resolve a device key to the alias for the given type. Priority: a thermostat's boolean power
 * reading; the category (per type, then global); the per-type key map; the key itself.
 */
export function resolveAlias(
  key: string,
  equipmentType: string,
  categoryMap?: Record<string, string>,
  category?: string,
  valueType?: string,
): string {
  if (equipmentType === "thermostat" && category === "power" && valueType === "boolean") {
    return THERMOSTAT_STATE_ALIAS;
  }
  if (category) {
    const perType = TYPE_CATEGORY_ALIASES[equipmentType as EquipmentType]?.[category];
    if (perType) return perType;
    if (categoryMap && categoryMap[category]) return categoryMap[category];
  }
  return STANDARD_ALIASES[equipmentType]?.[key] ?? key;
}

export function isRelevantData(category: string, equipmentType: string): boolean {
  return RELEVANT_DATA[equipmentType]?.includes(category) ?? false;
}

export function isRelevantOrder(key: string, equipmentType: string): boolean {
  if (BIND_ALL_ORDER_TYPES.has(equipmentType as EquipmentType)) return true;
  return RELEVANT_ORDERS[equipmentType]?.includes(key) ?? false;
}

/** One binding the form would create. */
export interface PlannedBinding {
  kind: "data" | "order";
  deviceId: string;
  /** `device_data.id` for data, `device_order.id` for orders. */
  sourceId: string;
  /** The key as the device publishes it. */
  key: string;
  /** The alias it is bound under, already made unique. */
  alias: string;
  category?: string;
}

/** Return a unique alias: "battery", "battery_2", "battery_3", etc. */
function uniqueAlias(base: string, used: Set<string>): string {
  if (!used.has(base)) return base;
  let n = 2;
  while (used.has(`${base}_${n}`)) n++;
  return `${base}_${n}`;
}

/** What an equipment already has, when the plan is for the rest (the missing bindings). */
interface PlanOptions {
  usedDataAliases: readonly string[];
  usedOrderAliases: readonly string[];
  /** `device_data.id` and `device_order.id` already bound: not planned again. */
  skipSourceIds: ReadonlySet<string>;
}

/** The bindings of these devices, in the order given, before the 8 and 8 cut. */
function planAll(
  devices: readonly DeviceWithData[],
  equipmentType: string,
  options?: PlanOptions,
  candidateByDevice?: Readonly<Record<string, string>>,
): PlannedBinding[] {
  const usedData = new Set<string>(options?.usedDataAliases);
  const usedOrders = new Set<string>(options?.usedOrderAliases);
  const plan: PlannedBinding[] = [];

  const push = (
    kind: "data" | "order",
    deviceId: string,
    item: { id: string; key: string; category?: string },
    base: string,
  ) => {
    if (options?.skipSourceIds.has(item.id)) return;
    const used = kind === "data" ? usedData : usedOrders;
    const alias = uniqueAlias(base, used);
    // An alias the API would refuse is left out, and does not take the name.
    if (alias.length > MAX_ALIAS) return;
    used.add(alias);
    plan.push({
      kind,
      deviceId,
      sourceId: item.id,
      key: item.key,
      alias,
      ...(item.category !== undefined ? { category: item.category } : {}),
    });
  };

  for (const device of devices) {
    const data = device.data ?? [];
    const orders = device.orders ?? [];
    if (CANDIDATE_BASED_TYPES.has(equipmentType as EquipmentType)) {
      const candidates = computeBindingCandidates(equipmentType as EquipmentType, data, orders);
      // No matching channel: the device gives nothing; several: the one picked in the form (Sowel's
      // `candidateByDevice`), else the first.
      const chosen =
        candidates.find((c) => c.id === candidateByDevice?.[device.id]) ?? candidates[0];
      if (!chosen) continue;
      const allowedData = new Set(chosen.dataKeys);
      const allowedOrders = new Set(chosen.orderKeys);
      // Sowel's spec 153: a ventilation's two on/off channels are the roles `low` (the first key,
      // sorted) and `high` (the second); the data of the same key take the same alias. Two plain
      // relays give `low` and `low_2` (the alias is unique): the user renames the second.
      const vmcAlias: Record<string, string> | null =
        equipmentType === "vmc"
          ? Object.fromEntries(
              chosen.orderKeys
                .slice()
                .sort((a, b) => a.localeCompare(b))
                .map((k, i) => [k, i === 0 ? "low" : "high"]),
            )
          : null;
      for (const d of data) {
        if (!allowedData.has(d.key)) continue;
        // Sowel's spec 190: a door's end-state word is read under `state`, whatever the device
        // calls it.
        const doorWord = equipmentType === "door" && isDoorEndStateData(d, chosen.orderKeys);
        push(
          "data",
          device.id,
          d,
          vmcAlias?.[d.key] ??
            (doorWord
              ? "state"
              : resolveAlias(d.key, equipmentType, DATA_CATEGORY_ALIASES, d.category, d.type)),
        );
      }
      for (const o of orders) {
        if (!allowedOrders.has(o.key)) continue;
        push(
          "order",
          device.id,
          o,
          vmcAlias?.[o.key] ??
            resolveAlias(o.key, equipmentType, ORDER_CATEGORY_ALIASES, o.category),
        );
      }
      continue;
    }
    // Decisions D148 and D155: on a relay with several outputs, a one-output type takes the chosen
    // output's order and data and none of the other outputs'; a heater and a valve also take
    // everything else the rules give them, a water heater nothing else.
    const channels = ONE_OUTPUT_TYPES.has(equipmentType as EquipmentType)
      ? computeBindingCandidates(equipmentType as EquipmentType, data, orders)
      : [];
    const output = channels.find((c) => c.id === candidateByDevice?.[device.id]) ?? channels[0];
    const others = channels.filter((c) => c !== output);
    const otherData = new Set(others.flatMap((c) => c.dataKeys));
    const otherOrders = new Set(others.flatMap((c) => c.orderKeys));
    // The module counts both outputs: a water heater on one of them takes no shared reading.
    const alone = equipmentType === "water_heater" ? output : undefined;
    for (const d of data) {
      if (otherData.has(d.key) || !isRelevantData(d.category, equipmentType)) continue;
      if (alone && !alone.dataKeys.includes(d.key)) continue;
      push(
        "data",
        device.id,
        d,
        resolveAlias(d.key, equipmentType, DATA_CATEGORY_ALIASES, d.category, d.type),
      );
    }
    for (const o of orders) {
      if (otherOrders.has(o.key)) continue;
      if (alone && !alone.orderKeys.includes(o.key)) continue;
      if (!output?.orderKeys.includes(o.key) && !isRelevantOrder(o.key, equipmentType)) continue;
      push(
        "order",
        device.id,
        o,
        resolveAlias(o.key, equipmentType, ORDER_CATEGORY_ALIASES, o.category),
      );
    }
  }
  return plan;
}

/** How many data and orders these devices would give, before the cut at 8 each. */
export function countPlanned(
  devices: readonly DeviceWithData[],
  equipmentType: string,
  candidateByDevice?: Readonly<Record<string, string>>,
): { data: number; orders: number } {
  const all = planAll(devices, equipmentType, undefined, candidateByDevice);
  const data = all.filter((b) => b.kind === "data").length;
  return { data, orders: all.length - data };
}

/**
 * The bindings to create for these devices (given in the order they were ticked): what the type
 * uses, under Sowel's aliases, data first, at most 8 of each kind. Pure.
 */
export function computeBindingPlan(
  devices: readonly DeviceWithData[],
  equipmentType: string,
  candidateByDevice?: Readonly<Record<string, string>>,
): PlannedBinding[] {
  const all = planAll(devices, equipmentType, undefined, candidateByDevice);
  return [
    ...all.filter((b) => b.kind === "data").slice(0, MAX_BINDINGS),
    ...all.filter((b) => b.kind === "order").slice(0, MAX_BINDINGS),
  ];
}

/**
 * Write a plan, one request after the previous one answered, data before orders. The first
 * refusal stops it and is thrown (the caller deletes the equipment again).
 */
export async function applyBindingPlan(
  equipmentId: string,
  plan: readonly PlannedBinding[],
): Promise<void> {
  for (const item of plan) {
    if (item.kind === "data") {
      await addDataBinding(equipmentId, { deviceDataId: item.sourceId, alias: item.alias });
    } else {
      await addOrderBinding(equipmentId, { deviceOrderId: item.sourceId, alias: item.alias });
    }
  }
}

/**
 * What the plan of the creation form would add today to an equipment: the plan of its bound
 * devices (in the order they are first bound), minus the items already bound, with aliases unique
 * against those it already uses, and at most 8 of each kind counting the bound ones. Pure.
 */
export function computeMissingBindings(
  devices: readonly DeviceWithData[],
  equipmentType: string,
  dataBindings: readonly DataBindingWithValue[],
  orderBindings: readonly OrderBindingWithDetails[],
): PlannedBinding[] {
  const bound = new Set([
    ...dataBindings.map((b) => b.deviceDataId),
    ...orderBindings.map((b) => b.deviceOrderId),
  ]);
  // A device with several channels: the missing items are those of the channel already bound;
  // with several bound, none of a channel's (which one the user means is not known).
  const candidateByDevice: Record<string, string> = {};
  const skip = new Set(bound);
  for (const device of devices) {
    const data = device.data ?? [];
    const orders = device.orders ?? [];
    const candidates = computeBindingCandidates(equipmentType as EquipmentType, data, orders);
    if (candidates.length < 2) continue;
    const items = candidates.map((c) => [
      ...data.filter((d) => c.dataKeys.includes(d.key)).map((d) => d.id),
      ...orders.filter((o) => c.orderKeys.includes(o.key)).map((o) => o.id),
    ]);
    const used = candidates.filter((_, i) => items[i].some((id) => bound.has(id)));
    if (used.length === 1) candidateByDevice[device.id] = used[0].id;
    if (used.length > 1) for (const id of items.flat()) skip.add(id);
  }
  const all = planAll(
    devices,
    equipmentType,
    {
      usedDataAliases: dataBindings.map((b) => b.alias),
      usedOrderAliases: orderBindings.map((b) => b.alias),
      skipSourceIds: skip,
    },
    candidateByDevice,
  );
  return [
    ...all
      .filter((b) => b.kind === "data")
      .slice(0, Math.max(0, MAX_BINDINGS - dataBindings.length)),
    ...all
      .filter((b) => b.kind === "order")
      .slice(0, Math.max(0, MAX_BINDINGS - orderBindings.length)),
  ];
}

/** The devices behind these ids with their data and orders, one read after the other; one that cannot be read is skipped. */
export async function fetchDevices(deviceIds: readonly string[]): Promise<DeviceWithData[]> {
  const devices: DeviceWithData[] = [];
  for (const id of deviceIds) {
    try {
      devices.push(await getDevice(id));
    } catch {
      // Skipped, as Sowel's: its items are not offered.
    }
  }
  return devices;
}

/**
 * Removes every binding of an equipment, data first, one request after the previous one answered.
 * The first refusal stops it and is thrown, so no binding is written over one that could not be
 * removed (Sowel's carries on).
 */
export async function removeAllBindings(
  equipmentId: string,
  dataBindings: readonly { id: string }[],
  orderBindings: readonly { id: string }[],
): Promise<void> {
  for (const b of dataBindings) await removeDataBinding(equipmentId, b.id);
  for (const b of orderBindings) await removeOrderBinding(equipmentId, b.id);
}
