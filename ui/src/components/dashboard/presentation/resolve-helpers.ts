// Ported from Sowel ui/src/components/dashboard/presentation/resolve-helpers.ts (commit e706a146).
// Cut: `formatRuntime` (the pool pump's). The bindings are found by `lib/binding-lookup.ts` (spec
// 124): `findToggleBinding` takes no categories, one list serves every relay.
import type { EquipmentWithDetails, OrderBindingWithDetails } from "../../../types";
import { relayStateBinding } from "../../../lib/binding-lookup";
import { findMainOnOffOrder, relayValue } from "../../equipments/bindingUtils";

// Spec 149: shared binding lookups for the presentation resolvers.
// These unify the 7 hand-rolled copies that had drifted across the desktop
// sub-widgets, the mobile card and the mobile tap action (issue #325).

/**
 * The on/off order the page's control sends (`findMainOnOffOrder`), and none when it is not a yes/no
 * or an ON/OFF one.
 */
export function findToggleBinding(
  bindings: readonly OrderBindingWithDetails[],
): OrderBindingWithDetails | undefined {
  const binding = findMainOnOffOrder(bindings);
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
 * Relay-style state from the canonical `on_off_state` data binding (category-first, `state` alias
 * fallback, spec 110): on, off, or `null` when there is no reading.
 */
export function relayStateOf(equipment: EquipmentWithDetails): boolean | null {
  return relayValue(relayStateBinding(equipment.dataBindings)?.value);
}
