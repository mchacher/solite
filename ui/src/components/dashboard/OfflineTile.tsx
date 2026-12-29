// Ported from Sowel ui/src/components/dashboard/OfflineTile.tsx (#1578): the tile of any offline
// equipment, as on the zone page: its icon and the badge, no last value and no control; a sensor
// keeps its low battery sign.
import { createElement } from "react";
import type { EquipmentWithDetails } from "../../types";
import { EquipmentStatusBadge } from "../equipments/EquipmentStatusBadge";
import { SensorValues } from "../equipments/SensorValues";
import { useEquipmentState } from "../equipments/useEquipmentState";
import { WidgetCard } from "./WidgetCard";
import { atRest, OFFLINE_TEXT } from "./offline-tile";
import { CUSTOM_ICON_REGISTRY, customIconProps } from "./widget-icons";

/** The equipment's icon, muted, or the one the user chose, drawn at rest. */
export function OfflineIcon({
  equipment,
  iconKey,
}: {
  equipment: EquipmentWithDetails;
  iconKey?: string;
}) {
  const { iconElement } = useEquipmentState(atRest(equipment));
  const custom = iconKey ? CUSTOM_ICON_REGISTRY[iconKey] : undefined;
  return (
    <div
      className={`opacity-55 text-text-tertiary ${
        custom ? "" : "[&>svg]:size-24 [&>svg]:stroke-1"
      }`}
    >
      {custom
        ? createElement(
            custom.component,
            customIconProps(custom, { on: false, level: undefined, position: undefined }),
          )
        : iconElement}
    </div>
  );
}

export function OfflineTile({
  label,
  sublabel,
  equipment,
  iconKey,
}: {
  label: string;
  sublabel?: string;
  equipment: EquipmentWithDetails;
  iconKey?: string;
}) {
  const { batteryBindings } = useEquipmentState(equipment);
  return (
    <WidgetCard muted label={label} sublabel={sublabel}>
      <div className="flex-1 min-h-0 flex items-center justify-center overflow-hidden max-sm:[&_svg]:size-16!">
        <OfflineIcon equipment={equipment} iconKey={iconKey} />
      </div>
      <div className="shrink-0 flex items-center justify-center gap-2 pt-1 pb-2">
        <EquipmentStatusBadge
          status="offline"
          reason={equipment.statusReason}
          className={OFFLINE_TEXT}
        />
        {equipment.type === "sensor" && (
          <SensorValues sensorBindings={[]} batteryBindings={batteryBindings} />
        )}
      </div>
    </WidgetCard>
  );
}
