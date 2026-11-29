// Ported from Sowel ui/src/components/dashboard/AddWidgetModal.tsx (commit e706a146), the classes
// and the layout unchanged. Cuts (spec 075): the Recipe tab and the pinnable recipes (no recipe of
// the box declares a tile), the timed entry (the box has no timed command), the awnings family
// (the box serves four), the `display` filter (replaced by the list of the types the box serves).
// Part of the lazy chunk of the add window.
import { useState, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { X, Box, Map as MapIcon } from "lucide-react";
import type { EquipmentWithDetails, ZoneWithChildren, WidgetFamily } from "../../types";
import { flattenZonesWithPath } from "../../lib/zone-path";
import { DASHBOARD_EQUIPMENT_TYPES } from "./widget-zone";

interface AddWidgetModalProps {
  equipments: EquipmentWithDetails[];
  zones: ZoneWithChildren[];
  onAddEquipment: (equipmentId: string) => void;
  onAddZone: (zoneId: string, family: WidgetFamily) => void;
  onClose: () => void;
}

const FAMILIES: WidgetFamily[] = ["lights", "shutters", "heating", "sensors"];

export function AddWidgetModal({
  equipments,
  zones,
  onAddEquipment,
  onAddZone,
  onClose,
}: AddWidgetModalProps) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<"equipment" | "zone">("equipment");
  const [selectedZoneId, setSelectedZoneId] = useState<string>("");
  const [selectedFamily, setSelectedFamily] = useState<WidgetFamily>("lights");
  const [eqZoneId, setEqZoneId] = useState<string>("");

  // Flatten zones for zone picker, labelled with their disambiguating path (spec 139)
  const flatZones = useMemo(() => flattenZonesWithPath(zones), [zones]);

  // Only the types the box serves are offered, so the picker and the API agree.
  const zoneEquipments = equipments.filter(
    (eq) => eq.zoneId === eqZoneId && DASHBOARD_EQUIPMENT_TYPES.includes(eq.type),
  );

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40">
      <div className="bg-surface rounded-lg w-full max-w-[480px] max-h-[80vh] flex flex-col mx-4 shadow-lg">
        {/* Header */}
        <div className="flex items-center justify-between px-5 py-4 border-b border-border-light">
          <h2 className="text-lead font-semibold text-text">{t("dashboard.addWidget")}</h2>
          <button
            onClick={onClose}
            aria-label={t("common.close")}
            className="text-text-tertiary hover:text-text transition-colors cursor-pointer"
          >
            <X size={18} strokeWidth={1.5} />
          </button>
        </div>

        {/* Tabs */}
        <div className="flex border-b border-border-light">
          <button
            onClick={() => setTab("equipment")}
            className={`flex-1 flex items-center justify-center gap-2 px-4 py-3 text-small font-medium transition-colors cursor-pointer ${
              tab === "equipment"
                ? "text-primary border-b-2 border-primary"
                : "text-text-secondary hover:text-text"
            }`}
          >
            <Box size={14} strokeWidth={1.5} />
            {t("dashboard.tabEquipment")}
          </button>
          <button
            onClick={() => setTab("zone")}
            className={`flex-1 flex items-center justify-center gap-2 px-4 py-3 text-small font-medium transition-colors cursor-pointer ${
              tab === "zone"
                ? "text-primary border-b-2 border-primary"
                : "text-text-secondary hover:text-text"
            }`}
          >
            <MapIcon size={14} strokeWidth={1.5} />
            {t("dashboard.tabZone")}
          </button>
        </div>

        {/* Content */}
        <div className="flex-1 overflow-y-auto p-4">
          {tab === "equipment" && (
            <div className="space-y-4">
              {/* Zone selector */}
              <div>
                <label className="block text-caption font-medium text-text-secondary mb-1">
                  {t("dashboard.selectZone")}
                </label>
                <select
                  value={eqZoneId}
                  onChange={(e) => setEqZoneId(e.currentTarget.value)}
                  className="w-full px-3 py-2 text-small border border-border bg-surface rounded-sm text-text"
                >
                  <option value="">{t("dashboard.chooseZone")}</option>
                  {flatZones.map((z) => (
                    <option key={z.id} value={z.id}>
                      {z.label}
                    </option>
                  ))}
                </select>
              </div>

              {/* Equipment list filtered by zone */}
              {eqZoneId && (
                <div className="space-y-0.5">
                  {zoneEquipments.map((eq) => (
                    <div key={eq.id} className="space-y-0.5">
                      <button
                        onClick={() => {
                          onAddEquipment(eq.id);
                          onClose();
                        }}
                        className="w-full text-left px-3 py-2 text-small text-text hover:bg-border-light rounded-sm transition-colors cursor-pointer"
                      >
                        {eq.name}
                        <span className="ml-2 text-micro text-text-tertiary">{eq.type}</span>
                      </button>
                    </div>
                  ))}
                  {zoneEquipments.length === 0 && (
                    <p className="text-small text-text-tertiary text-center py-4">
                      {t("dashboard.noEquipmentsAvailable")}
                    </p>
                  )}
                </div>
              )}
            </div>
          )}

          {tab === "zone" && (
            <div className="space-y-4">
              {/* Zone selector */}
              <div>
                <label className="block text-caption font-medium text-text-secondary mb-1">
                  {t("dashboard.selectZone")}
                </label>
                <select
                  value={selectedZoneId}
                  onChange={(e) => setSelectedZoneId(e.currentTarget.value)}
                  className="w-full px-3 py-2 text-small border border-border bg-surface rounded-sm text-text"
                >
                  <option value="">{t("dashboard.chooseZone")}</option>
                  {flatZones.map((z) => (
                    <option key={z.id} value={z.id}>
                      {z.label}
                    </option>
                  ))}
                </select>
              </div>

              {/* Family selector */}
              <div>
                <label className="block text-caption font-medium text-text-secondary mb-1">
                  {t("dashboard.selectFamily")}
                </label>
                <div className="grid grid-cols-2 gap-2">
                  {FAMILIES.map((f) => (
                    <button
                      key={f}
                      onClick={() => setSelectedFamily(f)}
                      className={`px-3 py-2 text-small font-medium rounded-sm border transition-colors cursor-pointer ${
                        selectedFamily === f
                          ? "border-primary bg-primary-light text-primary"
                          : "border-border text-text-secondary hover:bg-border-light"
                      }`}
                    >
                      {t(`dashboard.family.${f}`)}
                    </button>
                  ))}
                </div>
              </div>

              {/* Add button */}
              <button
                disabled={!selectedZoneId}
                onClick={() => {
                  if (selectedZoneId) {
                    onAddZone(selectedZoneId, selectedFamily);
                    onClose();
                  }
                }}
                className="w-full px-4 py-2.5 bg-primary-fill text-white text-small font-medium rounded-sm hover:bg-primary-fill-hover transition-colors disabled:opacity-50 cursor-pointer"
              >
                {t("dashboard.addZoneWidget")}
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
