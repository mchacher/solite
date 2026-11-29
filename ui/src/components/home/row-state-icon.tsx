// Ported from Sowel ui/src/components/home/row-state-icon.tsx (Sowel commit 5da84dc1, UI 1.87.0).
// Cuts (spec 069): the awning, the pool cover, the door and the gate (the box has the shutter
// only), and with them the imports of Sowel's backend `shared/door-state` and of the gate's helper.
import type { ReactNode } from "react";
import type { TFunction } from "i18next";
import type { EquipmentWithDetails } from "../../types";
import { ShutterIcon } from "../icons/ShutterIcons";
import { formatPercent } from "../../lib/format";

/** Types whose row reading is an open / closed or position pill (#1163). */
const STATE_ICON_TYPES = new Set(["shutter"]);

/** Whether this type's state lives in the row's icon, its pill only from `sm`. */
export function hasRowStateIcon(equipment: EquipmentWithDetails): boolean {
  return STATE_ICON_TYPES.has(equipment.type);
}

export interface RowState {
  /** The state-aware picto, or null to keep the type's own (moving, unknown). */
  icon: ReactNode | null;
  /** The state in words, for the icon's accessible label and tooltip. */
  label: string;
  /** A state that must stay readable on phones too: the icon has nothing to say it with. */
  keepPill: boolean;
}

function positionOf(equipment: EquipmentWithDetails): number | null {
  const binding = equipment.dataBindings.find(
    (db) => db.category === "shutter_position" || db.alias === "position",
  );
  return binding && typeof binding.value === "number" ? binding.value : null;
}

/**
 * The state a shutter row draws in its icon, with the same words as its pill (#1163): on a phone
 * the pill is gone from every row of the type, so the icon is where the state is read. Null for
 * other types, and when the position is not known.
 */
export function rowStateOf(equipment: EquipmentWithDetails, t: TFunction): RowState | null {
  if (equipment.type !== "shutter") return null;
  const position = positionOf(equipment);
  if (position === null) return null;
  return {
    icon: <ShutterIcon size={18} strokeWidth={1.5} position={position} />,
    label:
      position === 0
        ? t("controls.closed")
        : position === 100
          ? t("controls.opened")
          : t("controls.openedAt", { value: formatPercent(position) }),
    keepPill: false,
  };
}
