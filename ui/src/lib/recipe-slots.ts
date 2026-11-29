// Ported from Sowel ui/src/lib/recipe-slots.ts (Sowel commit 5da84dc1, UI 1.87.0). Kept:
// `matchesEquipmentType` (spec 070); the rest of the file is `lib/recipe-form.ts` here (spec 024).
import type { EquipmentType } from "../types";

/** Whether an equipment type satisfies a slot's `equipmentType` constraint. */
export function matchesEquipmentType(
  eqType: string,
  constraint: EquipmentType | EquipmentType[],
): boolean {
  const types = Array.isArray(constraint) ? constraint : [constraint];
  return types.some((t) => t === eqType);
}
