// Ported from Sowel src/shared/light-modules.ts and ui/src/lib/light-modules.ts (spec 266), for
// Solite's categories (`light_toggle` beside `toggle_power`, the reading `light_state`; spec 122,
// D153). Cut: the device its integration no longer announces, which the box does not have. A value
// that says neither on nor off is no reading: an unknown relay is shown as a dash, never as off.
// `crates/core/src/equipments/light_modules.rs` is the same rule for the recipes and the zones.
import type { EquipmentWithDetails, OrderBindingWithDetails } from "../types";
import { brightnessScale } from "./brightness";

type Light = Pick<EquipmentWithDetails, "type" | "dataBindings" | "orderBindings" | "statusReason">;

export interface Send {
  alias: string;
  value: unknown;
}

const LIGHT_TYPES: readonly string[] = ["light_onoff", "light_dimmable", "light_color"];

const isToggle = (order: OrderBindingWithDetails): boolean =>
  order.category === "light_toggle" || order.category === "toggle_power";
const isDimmer = (order: OrderBindingWithDetails): boolean =>
  order.category === "set_brightness" && order.type === "number";

/** A module is a device's order, one per alias; none below two, or when the plug comes first. */
function modulesOf(
  light: Light,
  wanted: (order: OrderBindingWithDetails) => boolean,
): OrderBindingWithDetails[] {
  if (!LIGHT_TYPES.includes(light.type)) return [];
  if (light.orderBindings.find(isToggle)?.ofPlug) return [];
  const aliases = new Set<string>();
  const modules = light.orderBindings.filter(
    (o) => wanted(o) && !o.ofPlug && !aliases.has(o.alias) && aliases.add(o.alias),
  );
  return modules.length > 1 ? modules : [];
}

/**
 * What switches the light: `first`, the send of the caller, and the same target to every other
 * module, in its own word. An OFF ends with `first`.
 */
export function switchSends(light: Light, first: Send, on: boolean): Send[] {
  const modules = modulesOf(light, isToggle);
  if (modules.length === 0) return [first];
  const word = on ? "ON" : "OFF";
  const others = modules
    .filter((o) => o.alias !== first.alias)
    .map((o) => ({
      alias: o.alias,
      value: o.enumValues?.find((v) => v.toUpperCase() === word) ?? word,
    }));
  return on ? [first, ...others] : [...others, first];
}

/**
 * What dims the light: `first`, on the scale of its own dimmer, and the same share of its own
 * scale to every other one. A level above the minimum never becomes the minimum.
 */
export function dimmerSends(light: Light, first: Send): Send[] {
  const modules = modulesOf(light, isDimmer);
  const { value } = first;
  if (modules.length === 0 || typeof value !== "number") return [first];
  const from = brightnessScale(light.orderBindings.find((o) => o.alias === first.alias));
  const share = Math.min(1, Math.max(0, (value - from.min) / (from.max - from.min)));
  return modules.map((o) => {
    if (o.alias === first.alias) return first;
    const { min, max } = brightnessScale(o);
    const level = Math.round(min + share * (max - min));
    return { alias: o.alias, value: share > 0 ? Math.max(min + 1, level) : level };
  });
}

function says(value: unknown): boolean | null {
  if (value === true || value === 1) return true;
  if (value === false || value === 0) return false;
  const word = typeof value === "string" ? value.toUpperCase() : "";
  return word === "ON" ? true : word === "OFF" ? false : null;
}

/**
 * Whether one module is on. `undefined` below two modules, or when none has a reading. An offline
 * module does not count, unless all are: frozen on ON, it would keep the light on.
 */
export function lightIsOn(light: Light): boolean | undefined {
  const readings = modulesOf(light, isToggle).flatMap(({ deviceId, key }) => {
    const own = light.dataBindings.filter((d) => d.deviceId === deviceId);
    const states = own.filter((d) => d.category === "light_state");
    const reading = own.find((d) => d.key === key) ?? (states.length === 1 ? states[0] : null);
    const on = says(reading?.value);
    return on === null ? [] : [{ deviceId, on }];
  });
  if (readings.length === 0) return undefined;
  const offline = light.statusReason?.offlineDeviceIds ?? [];
  const live = readings.filter((r) => !offline.includes(r.deviceId));
  return (live.length > 0 ? live : readings).some((r) => r.on);
}

/** Whether a zone's card counts a light as on: one of its modules, else its `light_state`. */
export function countsAsLit(light: Light): boolean {
  const value = light.dataBindings.find((b) => b.category === "light_state")?.value;
  return lightIsOn(light) ?? (value === true || value === "ON" || value === 1);
}

/**
 * Sends each order, together. Every one is tried; when some fail, the first failure is thrown,
 * once the others have gone.
 */
export async function sendAll(
  sends: readonly Send[],
  execute: (alias: string, value: unknown) => Promise<void>,
): Promise<void> {
  const results = await Promise.allSettled(sends.map(({ alias, value }) => execute(alias, value)));
  const failed = results.find((r) => r.status === "rejected");
  if (failed) throw failed.reason;
}
