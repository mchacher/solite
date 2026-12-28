// Subset of Sowel's `src/shared/heater-contract.ts` (spec 217) as `ui/src/lib/heater-contract.ts`
// re-exports it, for the relay wiring only (spec 084): `HeaterState`, `relayMode` and
// `resolveHeaterState`, `isHeaterRunning` and `heaterModeOrder`, with the relay branches copied
// unchanged. Named deviation (`docs/sowel-subset.md`): the pilot wire (`pilot_wire_mode` data,
// `set_pilot_wire_mode` order, `HEATER_CATEGORY_ALIASES`, `pilotWireBindingKeys`,
// `zoneHeaterModes`) is not ported, no device of Solite produces it; the state is always the relay.
// The relay's reading and order are found by the common rule (spec 124).
import type { DataCategory, OrderCategory } from "../types";
import { relayOrder, relayStateBinding } from "./binding-lookup";

/** The modes of a relay heater: ON is eco, OFF is comfort. */
export type HeaterMode = "comfort" | "eco";

export type HeaterState = {
  wiring: "relay";
  mode: HeaterMode | null;
  modes: readonly HeaterMode[];
};

interface HeaterData {
  alias: string;
  category?: DataCategory;
  value?: unknown;
}

const RELAY_MODES = ["comfort", "eco"] as const;

/** The state of a heater. `mode: null` is unknown, never comfort. */
export function resolveHeaterState(data: readonly HeaterData[]): HeaterState {
  const relay = relayStateBinding(data);
  return { wiring: "relay", mode: relayMode(relay?.value), modes: RELAY_MODES };
}

/** ON is eco, OFF is comfort; anything else, a missing reading included, is unknown. */
export function relayMode(value: unknown): HeaterMode | null {
  if (value === true) return "eco";
  if (value === false) return "comfort";
  const text = typeof value === "string" ? value.toUpperCase() : "";
  if (text === "ON") return "eco";
  if (text === "OFF") return "comfort";
  return null;
}

/** The radiator heats: comfort. */
export function isHeaterRunning(state: HeaterState): boolean {
  return state.mode === "comfort";
}

interface HeaterModeOrderBinding {
  alias: string;
  category?: OrderCategory;
  enumValues?: readonly string[] | null;
}

/**
 * The order that puts a relay heater in `mode`: the relay's ON for eco, OFF for comfort, in the
 * spelling its enum declares; null when it has no on/off order.
 */
export function heaterModeOrder(
  orders: readonly HeaterModeOrderBinding[],
  mode: HeaterMode,
): { alias: string; value: string } | null {
  const toggle = relayOrder(orders);
  if (!toggle) return null;
  const pattern = mode === "eco" ? /^on$/i : /^off$/i;
  const value = toggle.enumValues?.find((v) => pattern.test(v)) ?? (mode === "eco" ? "ON" : "OFF");
  return { alias: toggle.alias, value };
}
