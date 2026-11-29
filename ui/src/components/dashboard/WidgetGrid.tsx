// Ported from Sowel ui/src/components/dashboard/WidgetGrid.tsx (commit e706a146). The grid and
// its detail sheets stay here; the edit mode (`@dnd-kit`, the pickers, the rename) moved to
// DashboardEditor.tsx and the sheets to WidgetDetailSheet.tsx, both loaded on first use
// (spec 075: a lazy chunk, the first load keeps its budget). Cuts: the guarded gate (the box has
// none). The tiles are in WidgetRenderer.tsx.
import { lazy, Suspense, useState } from "react";
import { useTranslation } from "react-i18next";
import { Loader2 } from "lucide-react";
import type { DashboardWidget, EquipmentWithDetails, ZoneWithChildren } from "../../types";
import { useIsMobile } from "../../hooks/useIsMobile";
import { WidgetRenderer } from "./WidgetRenderer";

// The lazy chunk: dnd-kit, the pickers, the rename, the phone's sheets.
const DashboardEditor = lazy(() =>
  import("./DashboardEditor").then((m) => ({ default: m.DashboardEditor })),
);
const EquipmentDetailSheet = lazy(() =>
  import("./WidgetDetailSheet").then((m) => ({ default: m.EquipmentDetailSheet })),
);
const ZoneDetailSheet = lazy(() =>
  import("./WidgetDetailSheet").then((m) => ({ default: m.ZoneDetailSheet })),
);

interface WidgetGridProps {
  widgets: DashboardWidget[];
  equipmentMap: Map<string, EquipmentWithDetails>;
  zoneMap: Map<string, ZoneWithChildren>;
  /** zoneId to path-aware label (spec 139), used wherever a widget shows a zone name. */
  zoneLabels: Map<string, string>;
  /** equipmentId to zone qualifier (spec 139) for the homonyms on this dashboard. */
  equipmentZones: Map<string, string>;
  equipments: EquipmentWithDetails[];
  editMode: boolean;
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>;
  onReorder: (order: string[]) => void;
  onDelete: (id: string) => void;
  onWrite: (write: () => Promise<unknown>) => Promise<void>;
}

export function WidgetGrid({
  widgets,
  equipmentMap,
  zoneMap,
  zoneLabels,
  equipmentZones,
  equipments,
  editMode,
  onExecuteOrder,
  onReorder,
  onDelete,
  onWrite,
}: WidgetGridProps) {
  const { t } = useTranslation();
  const isMobile = useIsMobile();
  const [detailWidgetId, setDetailWidgetId] = useState<string | null>(null);

  // Find the widget being shown in bottom sheet (auto-clears if widget was deleted)
  const detailWidget = detailWidgetId
    ? (widgets.find((w) => w.id === detailWidgetId) ?? null)
    : null;
  const detailEquipment =
    detailWidget?.type === "equipment" && detailWidget.equipmentId
      ? equipmentMap.get(detailWidget.equipmentId)
      : undefined;

  if (!editMode) {
    return (
      <>
        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-2 sm:gap-3">
          {widgets.map((widget) => (
            <WidgetRenderer
              key={widget.id}
              widget={widget}
              equipmentMap={equipmentMap}
              zoneMap={zoneMap}
              zoneLabels={zoneLabels}
              equipmentZones={equipmentZones}
              equipments={equipments}
              onExecuteOrder={onExecuteOrder}
              isMobile={isMobile}
              onOpenDetail={() => setDetailWidgetId(widget.id)}
            />
          ))}
        </div>

        {/* Mobile bottom sheet */}
        <Suspense fallback={null}>
          {detailWidget && detailEquipment && (
            <EquipmentDetailSheet
              widget={detailWidget}
              equipment={detailEquipment}
              equipmentZone={equipmentZones.get(detailEquipment.id)}
              onExecuteOrder={onExecuteOrder}
              onClose={() => setDetailWidgetId(null)}
            />
          )}
          {detailWidget && detailWidget.type === "zone" && detailWidget.zoneId && (
            <ZoneDetailSheet
              widget={detailWidget}
              zone={zoneMap.get(detailWidget.zoneId) ?? null}
              zoneLabel={zoneLabels.get(detailWidget.zoneId)}
              equipments={equipments}
              onClose={() => setDetailWidgetId(null)}
            />
          )}
        </Suspense>
      </>
    );
  }

  return (
    <Suspense
      fallback={
        <div
          className="flex items-center justify-center py-20"
          role="status"
          aria-label={t("common.loading")}
        >
          <Loader2 size={24} className="animate-spin text-text-tertiary" />
        </div>
      }
    >
      <DashboardEditor
        widgets={widgets}
        equipmentMap={equipmentMap}
        zoneMap={zoneMap}
        zoneLabels={zoneLabels}
        equipmentZones={equipmentZones}
        equipments={equipments}
        isMobile={isMobile}
        onExecuteOrder={onExecuteOrder}
        onReorder={onReorder}
        onDelete={onDelete}
        onWrite={onWrite}
      />
    </Suspense>
  );
}
