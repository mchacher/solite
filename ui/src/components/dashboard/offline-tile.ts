// Ported from Sowel ui/src/components/dashboard/offline-tile.ts and
// equipments/useShownOffline.ts (#1578). Cuts: the annexes and the solar panel (the box has
// neither), so every type gives way to the offline tile.
import type { EquipmentWithDetails } from "../../types";

/** An offline card steps back: its surface and its texts at 75 %, no shadow. */
export const OFFLINE_CARD = "bg-surface/75 shadow-none";
export const OFFLINE_TEXT = "opacity-75";

/** Sowel's `shownStatus`: an equipment with no data bound is not set up, nothing is marked. */
export function hasData(equipment: EquipmentWithDetails): boolean {
  return equipment.dataBindings.length > 0;
}

/** The equipment without its last values, so that nothing drawn from it shows a state. */
export function atRest(equipment: EquipmentWithDetails): EquipmentWithDetails {
  return { ...equipment, dataBindings: equipment.dataBindings.map((b) => ({ ...b, value: null })) };
}
