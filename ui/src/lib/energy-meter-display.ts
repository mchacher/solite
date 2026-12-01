// Subset of Sowel ui/src/lib/energy-meter-display.ts (origin/main, spec 091): the live power's
// binding only. Cut: the voltage, current and power-factor pickers and `formatWatts` (no surface of
// the box shows them), and `pickLivePowerW` (the tile judges freshness from the binding).
import type { DataBindingWithValue } from "../types";

/**
 * The binding behind an energy meter's live instantaneous power (Sowel issue #376): the
 * `power`-category binding with a numeric value, and only that one. A boolean `power` is not watts.
 */
export function pickLivePowerBinding(
  bindings: DataBindingWithValue[],
): DataBindingWithValue | undefined {
  return bindings.find((b) => b.category === "power" && typeof b.value === "number");
}
