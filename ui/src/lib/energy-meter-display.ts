// Subset of Sowel ui/src/lib/energy-meter-display.ts (origin/main cb595679, spec 096): the pickers
// of the live power's binding, the voltage, the current and the power factor, and `formatWatts`.
// Cut: `pickLivePowerW` (the tile judges freshness from the binding).
import type { DataBindingWithValue } from "../types";
import { formatPowerParts } from "./format";

/**
 * The binding behind an energy meter's live instantaneous power (Sowel issue #376): the
 * `power`-category binding with a numeric value, and only that one. A boolean `power` is not watts.
 */
export function pickLivePowerBinding(
  bindings: DataBindingWithValue[],
): DataBindingWithValue | undefined {
  return bindings.find((b) => b.category === "power" && typeof b.value === "number");
}

/** First numeric voltage binding (V), or null when not bound. */
export function pickVoltageV(bindings: DataBindingWithValue[]): number | null {
  const b = bindings.find((b) => b.category === "voltage" && typeof b.value === "number");
  return b ? (b.value as number) : null;
}

/** First numeric current binding (A), or null when not bound. */
export function pickCurrentA(bindings: DataBindingWithValue[]): number | null {
  const b = bindings.find((b) => b.category === "current" && typeof b.value === "number");
  return b ? (b.value as number) : null;
}

/**
 * First numeric power-factor binding, or null. No dedicated data category
 * exists: devices expose it as `generic` under a `power_factor` or `pf`
 * alias, which is what we match on.
 */
export function pickPowerFactor(bindings: DataBindingWithValue[]): number | null {
  const b = bindings.find(
    (b) => (b.alias === "power_factor" || b.alias === "pf") && typeof b.value === "number",
  );
  return b ? (b.value as number) : null;
}

/** Format a watt value: 1257 gives "1,3" kW, 850 gives "850" W (lib/format). */
export function formatWatts(w: number): { value: string; unit: string } {
  return formatPowerParts(w);
}
