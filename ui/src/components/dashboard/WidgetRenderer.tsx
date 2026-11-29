// Ported from Sowel ui/src/components/dashboard/WidgetGrid.tsx (commit e706a146), `WidgetRenderer`:
// what one widget shows, on a phone or not. Cuts (spec 075): the recipe tile, the timed tile and
// the guarded gate (`onConfirmAction`). Kept in the first-load code: the grid and the edit mode
// (lazy) both render through it.
import { useTranslation } from "react-i18next";
import type { DashboardWidget, EquipmentWithDetails, ZoneWithChildren } from "../../types";
import { EquipmentWidget } from "./EquipmentWidget";
import { ZoneWidget } from "./ZoneWidget";
import { MobileWidgetCard } from "./MobileWidgetCard";
import { MobileZoneCard } from "./MobileZoneCard";
import { getMobileClickAction } from "./mobile-click-action";

export function WidgetRenderer({
  widget,
  equipmentMap,
  zoneMap,
  zoneLabels,
  equipmentZones,
  equipments,
  onExecuteOrder,
  isMobile,
  onOpenDetail,
  editMode,
}: {
  widget: DashboardWidget;
  equipmentMap: Map<string, EquipmentWithDetails>;
  zoneMap: Map<string, ZoneWithChildren>;
  zoneLabels: Map<string, string>;
  equipmentZones: Map<string, string>;
  equipments: EquipmentWithDetails[];
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>;
  isMobile?: boolean;
  onOpenDetail?: () => void;
  editMode?: boolean;
}) {
  const { t } = useTranslation();

  if (widget.type === "equipment" && widget.equipmentId) {
    const equipment = equipmentMap.get(widget.equipmentId);
    // An equipment removed while its tile is shown: the tile goes with it (spec 075, edge cases).
    if (!equipment) return null;
    const equipmentZone = equipmentZones.get(widget.equipmentId);

    // On mobile: ALL equipment widgets use compact MobileWidgetCard
    if (isMobile) {
      const mobileClick = editMode
        ? undefined
        : getMobileClickAction(widget, equipment, t, onExecuteOrder, onOpenDetail);
      return (
        <MobileWidgetCard
          widget={widget}
          equipment={equipment}
          equipmentZone={equipmentZone}
          onClick={mobileClick?.run}
          tapKind={mobileClick?.kind}
          editMode={editMode}
        />
      );
    }

    return (
      <EquipmentWidget
        widget={widget}
        equipment={equipment}
        equipmentZone={equipmentZone}
        onExecuteOrder={onExecuteOrder}
        editMode={editMode}
      />
    );
  }
  if (widget.type === "zone" && widget.zoneId) {
    const zone = zoneMap.get(widget.zoneId) ?? null;
    // On mobile: zone widgets open detail sheet
    if (isMobile) {
      return (
        <MobileZoneCard
          widget={widget}
          zone={zone}
          zoneLabel={zoneLabels.get(widget.zoneId)}
          equipments={equipments}
          onClick={editMode ? undefined : onOpenDetail}
          editMode={editMode}
        />
      );
    }

    return (
      <ZoneWidget
        widget={widget}
        zone={zone}
        zoneLabel={zoneLabels.get(widget.zoneId)}
        equipments={equipments}
      />
    );
  }
  return null;
}
