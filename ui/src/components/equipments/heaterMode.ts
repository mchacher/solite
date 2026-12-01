// Subset of Sowel ui/src/components/equipments/heaterMode.ts (Sowel commit 5da84dc1, UI 1.87.0):
// the relay modes only (spec 084), the two functions otherwise unchanged.
import { isHeaterRunning, type HeaterMode, type HeaterState } from "../../lib/heater-contract";

/** i18n key of a heater mode; null is an unknown one. */
export function heaterModeKey(mode: HeaterMode | null): string {
  return `controls.heater.${mode ?? "unknown"}`;
}

/** Warm for the comfort, primary for the eco, neutral when unknown. */
export function heaterModeTint(state: HeaterState): string {
  if (isHeaterRunning(state)) return "bg-heat/10 text-heat";
  if (state.mode === null) return "bg-border-light text-text-secondary";
  return "bg-primary/10 text-primary";
}
