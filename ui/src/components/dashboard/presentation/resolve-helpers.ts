// Ported from Sowel ui/src/components/dashboard/presentation/resolve-helpers.ts (commit e706a146).
// Cuts: `formatRuntime` (the pool pump's); `findDataByCategory` is written inline (Solite's
// bindingUtils does not carry it), with the same category-first rule.
import type { EquipmentWithDetails, OrderBindingWithDetails, OrderCategory } from "../../../types";
import { findOrderByCategory, relayValue } from "../../equipments/bindingUtils";

// Spec 149: shared binding lookups for the presentation resolvers.
// These unify the 7 hand-rolled copies that had drifted across the desktop
// sub-widgets, the mobile card and the mobile tap action (issue #325).

/**
 * Find the ON/OFF toggle order binding, category-first (spec 110) with the
 * legacy alias/shape fallback, and reject non-togglable types.
 */
export function findToggleBinding(
  bindings: readonly OrderBindingWithDetails[],
  categories: readonly OrderCategory[],
): OrderBindingWithDetails | undefined {
  const binding =
    findOrderByCategory(bindings, categories, ["state"]) ??
    bindings.find((ob) => ob.type === "boolean" || (ob.alias === "state" && ob.type === "enum"));
  if (!binding) return undefined;
  return binding.type === "enum" || binding.type === "boolean" ? binding : undefined;
}

/**
 * Values a toggle control sends. Enum values are matched case-insensitively
 * with a literal ON/OFF fallback; boolean orders send true/false, except a
 * boolean binding aliased `state`, which keeps the historical ON/OFF strings
 * (legacy relay contract preserved from the pre-resolver sub-widgets).
 */
export function toggleValues(binding: OrderBindingWithDetails): {
  onValue: unknown;
  offValue: unknown;
} {
  if (binding.type === "boolean" && binding.alias !== "state") {
    return { onValue: true, offValue: false };
  }
  return {
    onValue: binding.enumValues?.find((v) => /^on$/i.test(v)) ?? "ON",
    offValue: binding.enumValues?.find((v) => /^off$/i.test(v)) ?? "OFF",
  };
}

/**
 * Relay-style state from the canonical `light_state` data binding (category-first, `state` alias
 * fallback, spec 110): on, off, or `null` when there is no reading.
 */
export function relayStateOf(equipment: EquipmentWithDetails): boolean | null {
  const binding =
    equipment.dataBindings.find((b) => b.category === "light_state") ??
    equipment.dataBindings.find((b) => b.alias === "state");
  return relayValue(binding?.value);
}
