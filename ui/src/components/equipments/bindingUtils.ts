// `findMainOnOffOrder`, `relayStateOn` and `allSupportStop` are Sowel's (ui/src/lib/binding-utils.ts,
// Sowel commit 5da84dc1), with the minimal binding types they take. Then the binding plan of the
// equipment form, Sowel's `computeBindingPlan`: what each type binds and under which alias comes from
// its contract (`lib/equipment-contracts.ts`), the channels of a device from
// `lib/binding-candidates.ts`. The core plans the proposals by the same rules (`propose.rs`);
// `crates/core/tests/fixtures/binding-plans.json` holds the two together (spec 123). Differences:
// at most 8 data and 8 order bindings, aliases of at most 32 characters (the API's bounds);
// `applyBindingPlan` and `removeAllBindings` stop at the first refusal and throw it (Sowel's carry
// on); a one-output type takes one output of a relay (D148), a water heater nothing more (D155).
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
import { moveOrder, relayOrder, relayStateBinding } from "../../lib/binding-lookup";
import {
  CANDIDATE_BASED_TYPES,
  ONE_OUTPUT_TYPES,
  computeBindingCandidates,
  isDoorEndStateData,
  isOnOffOrder,
  isThermostatDevice,
} from "../../lib/binding-candidates";
import {
  isOwnReading,
  isOwnUse,
  isRelevantData,
  isRelevantOrder,
  resolveAlias,
} from "../../lib/equipment-contracts";

interface MinimalOrderBinding {
  alias: string;
  category?: OrderCategory;
}

interface MinimalDataBinding {
  alias: string;
  category?: DataCategory;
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
    relayOrder(bindings) ??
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
  return isBooleanKnown("on_off_state", value) ? isBooleanActive("on_off_state", value) : null;
}

/**
 * Whether a relay-style equipment (light, heater, plug, valve, pump) is on: the
 * first binding of category `on_off_state`, else of alias `state`, read by
 * `relayValue`. The controls and the row's tile (spec 208) read it here, so they
 * never disagree. False when there is no such binding.
 */
export function relayStateOn(
  bindings: readonly (MinimalDataBinding & { value?: unknown })[],
): boolean {
  return relayValue(relayStateBinding(bindings)?.value) === true;
}

/** The minimal shape `allSupportStop` needs. */
interface EquipmentLikeForStopCheck {
  orderBindings: readonly { alias: string; category?: OrderCategory; enumValues?: string[] }[];
}

/**
 * Ported from Sowel ui/src/lib/binding-utils.ts (spec 069), unchanged: true unless at least one of
 * the given equipments' shutter move order signals "no real Stop" by omitting "STOP" from its
 * enumValues (some bridges cannot stop the motor mid-travel). The shutter's own control makes the
 * same check for its Stop button.
 */
export function allSupportStop(equipments: readonly EquipmentLikeForStopCheck[]): boolean {
  for (const eq of equipments) {
    const moveBinding = moveOrder(eq.orderBindings);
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

interface PlanOptions {
  /** What an equipment already has, when the plan is for the rest (the missing bindings). */
  usedDataAliases?: readonly string[];
  usedOrderAliases?: readonly string[];
  /** `device_data.id` and `device_order.id` already bound: not planned again. */
  skipSourceIds?: ReadonlySet<string>;
  /** Readings the other equipments have: a consumption is not counted twice (decision D161). */
  readElsewhere?: ReadonlySet<string>;
}

/** The readings of the other equipments, for `readElsewhere` (Sowel's `readingsOfOthers`). */
export function readingsOfOthers(
  equipments: readonly { id: string; dataBindings: readonly { deviceDataId: string }[] }[],
  exceptId?: string,
): ReadonlySet<string> {
  return new Set(
    equipments.flatMap((e) => (e.id === exceptId ? [] : e.dataBindings.map((b) => b.deviceDataId))),
  );
}

/**
 * Whether the device is a relay: it reads `on_off_state` and is no thermostat. Bound on a
 * thermostat, its `toggle_power` is the plug's beside it, not the thermostat's on/off.
 */
function isPlugRelay(device: DeviceWithData): boolean {
  const data = device.data ?? [];
  return (
    data.some((d) => d.category === "on_off_state") &&
    !isThermostatDevice(data, device.orders ?? [])
  );
}

/**
 * The alias of a device's order on an equipment of this type, for the plan and the "Add order"
 * dialog alike: Sowel's `resolveAlias`, but a plug's relay beside a thermostat takes `state`
 * (Sowel's `plugRelayAlias`), never the alias of the thermostat's own on/off.
 */
export function orderAlias(
  order: { key: string; category?: string },
  device: DeviceWithData,
  equipmentType: string,
): string {
  if (equipmentType === "thermostat" && order.category === "toggle_power" && isPlugRelay(device)) {
    return "state";
  }
  return resolveAlias(order.key, equipmentType, "orders", order.category);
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
    if (options?.skipSourceIds?.has(item.id)) return;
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
    // A device whose power or energy another equipment reads: what it measures is counted there.
    const elsewhere = (device.data ?? []).some(
      (d) =>
        (d.category === "power" || d.category === "energy") && options?.readElsewhere?.has(d.id),
    );
    const data = (device.data ?? []).filter(
      (d) => !(elsewhere && isOwnUse(d.category, equipmentType)),
    );
    const orders = device.orders ?? [];
    if (CANDIDATE_BASED_TYPES.has(equipmentType as EquipmentType)) {
      const candidates = computeBindingCandidates(equipmentType as EquipmentType, data, orders);
      // No matching channel: the device gives nothing; several: the one picked in the form (Sowel's
      // `candidateByDevice`), else the first.
      const chosen =
        candidates.find((c) => c.id === candidateByDevice?.[device.id]) ?? candidates[0];
      if (!chosen) continue;
      const allowedData = new Set(chosen.dataKeys);
      // The readings of the whole device (its power, its battery): not on a device with several
      // channels, which counts them together (decision D161).
      if (candidates.length === 1) {
        for (const d of data) if (isOwnReading(d.category, equipmentType)) allowedData.add(d.key);
      }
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
            (doorWord ? "state" : resolveAlias(d.key, equipmentType, "data", d.category, d.type)),
        );
      }
      for (const o of orders) {
        if (!allowedOrders.has(o.key)) continue;
        push("order", device.id, o, vmcAlias?.[o.key] ?? orderAlias(o, device, equipmentType));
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
    // Sowel's `bindsOnOffOf` (spec 264): a thermostat reads its own on/off, never a plug's.
    const foreignOnOff = equipmentType === "thermostat" && !isThermostatDevice(data, orders);
    // What a heater's relay measures is not the radiator: it only drives the pilot wire.
    const shared = others.length > 0 || (equipmentType === "heater" && orders.some(isOnOffOrder));
    for (const d of data) {
      if (otherData.has(d.key) || !isRelevantData(d.category, equipmentType)) continue;
      if (foreignOnOff && d.category === "on_off_state") continue;
      if (alone && !alone.dataKeys.includes(d.key)) continue;
      if (shared && isOwnReading(d.category, equipmentType)) continue;
      push("data", device.id, d, resolveAlias(d.key, equipmentType, "data", d.category, d.type));
    }
    for (const o of orders) {
      if (otherOrders.has(o.key)) continue;
      if (alone && !alone.orderKeys.includes(o.key)) continue;
      if (!output?.orderKeys.includes(o.key) && !isRelevantOrder(o.key, equipmentType, o.category))
        continue;
      push("order", device.id, o, orderAlias(o, device, equipmentType));
    }
  }
  return plan;
}

/** How many data and orders these devices would give, before the cut at 8 each. */
export function countPlanned(
  devices: readonly DeviceWithData[],
  equipmentType: string,
  candidateByDevice?: Readonly<Record<string, string>>,
  readElsewhere?: ReadonlySet<string>,
): { data: number; orders: number } {
  const all = planAll(devices, equipmentType, { readElsewhere }, candidateByDevice);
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
  readElsewhere?: ReadonlySet<string>,
): PlannedBinding[] {
  const all = planAll(devices, equipmentType, { readElsewhere }, candidateByDevice);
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
  readElsewhere?: ReadonlySet<string>,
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
      readElsewhere,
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
