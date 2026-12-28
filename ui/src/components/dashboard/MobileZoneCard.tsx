// Ported from Sowel ui/src/components/dashboard/WidgetGrid.tsx (commit e706a146), `MobileZoneCard`
// and its family table (the file's other parts are in WidgetRenderer.tsx, WidgetGrid.tsx and the
// lazy DashboardEditor.tsx). Cuts (spec 075): the awning, water and pool families and the heater
// (the box serves four families, the heater is not one).
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { DashboardWidget, EquipmentWithDetails, ZoneWithChildren } from "../../types";
import { LightBulbIcon, ShutterWidgetIcon, ThermometerIcon, MultiSensorIcon } from "./WidgetIcons";
import { shutterLevel } from "./widget-icons";
import { TapGlyph } from "./TapGlyph";
import { thermostatPowerStateBinding } from "../../lib/thermostat-state";
import { formatPercent, formatTemperature } from "../../lib/format";
import { countsAsLit } from "../../lib/light-modules";
import { zonePositionBinding } from "../../lib/binding-lookup";
import { equipmentsOfZoneFamily } from "./widget-zone";
import { SENSOR_ALERT_LABELS, summarizeZoneSensors } from "./zone-sensors";

// Compact zone card for mobile (exported for its test)
export function MobileZoneCard({
  widget,
  zone,
  zoneLabel,
  equipments,
  onClick,
  editMode,
}: {
  widget: DashboardWidget;
  zone: ZoneWithChildren | null;
  zoneLabel?: string;
  equipments: EquipmentWithDetails[];
  onClick?: () => void;
  editMode?: boolean;
}) {
  const { t } = useTranslation();
  const label = widget.label || zoneLabel || zone?.name || t("dashboard.unknownZone");
  const family = widget.family;

  // Filter equipments for this zone + family
  const filtered = equipmentsOfZoneFamily(equipments, zone, family);

  // Compute icon with live state
  const { icon, stateText, alert } = ((): {
    icon: ReactNode;
    stateText: string | null;
    alert?: boolean;
  } => {
    if (family === "lights") {
      let onCount = 0;
      for (const eq of filtered) {
        if (countsAsLit(eq)) onCount++;
      }
      const anyOn = onCount > 0;
      return {
        icon: <LightBulbIcon on={anyOn} />,
        stateText: filtered.length > 0 ? `${onCount}/${filtered.length}` : null,
      };
    }
    if (family === "shutters") {
      const positions: number[] = [];
      for (const eq of filtered) {
        const b = zonePositionBinding(eq.dataBindings);
        if (b && typeof b.value === "number") positions.push(b.value);
      }
      const avg =
        positions.length > 0
          ? Math.round(positions.reduce((a, b) => a + b, 0) / positions.length)
          : null;
      const level = avg !== null ? shutterLevel(avg) : null;
      const text =
        avg === 100
          ? t("controls.opened")
          : avg === 0
            ? t("controls.closed")
            : avg !== null
              ? formatPercent(avg)
              : null;
      return { icon: <ShutterWidgetIcon level={level} />, stateText: text };
    }
    if (family === "heating") {
      const temps: number[] = [];
      let anyOn = false;
      for (const eq of filtered) {
        const temp = eq.dataBindings.find((b) => b.alias === "temperature");
        if (temp && typeof temp.value === "number") temps.push(temp.value);
        const power = thermostatPowerStateBinding(eq.dataBindings);
        if (power?.value === true) anyOn = true;
      }
      const avg = temps.length > 0 ? temps.reduce((a, b) => a + b, 0) / temps.length : null;
      return {
        icon: <ThermometerIcon warm={anyOn} />,
        stateText: avg !== null ? formatTemperature(avg, { style: "compact" }) : null,
      };
    }
    if (family === "sensors") {
      const { alerts } = summarizeZoneSensors(filtered);
      return {
        icon: <MultiSensorIcon alert={alerts.length > 0} />,
        stateText: alerts.map((alert) => t(SENSOR_ALERT_LABELS[alert])).join(", ") || null,
        alert: alerts.length > 0,
      };
    }
    return { icon: null, stateText: null };
  })();

  // Spec 196: a zone tile opens its sheet, and says so in the corner like
  // the equipment cards.
  const opens = !!onClick && !editMode;
  return (
    <button
      type="button"
      onClick={onClick}
      className={`card relative p-2 flex flex-col items-center h-[120px] overflow-hidden w-full text-left ${
        opens ? "cursor-pointer active:scale-[0.98]" : ""
      } transition-transform`}
    >
      {opens && <TapGlyph kind="sheet" />}
      {/* Label */}
      <span
        className={`text-caption font-semibold text-text truncate w-full text-center ${
          editMode ? "pl-5 pr-8" : opens ? "px-4" : ""
        }`}
      >
        {label}
      </span>

      {/* Icon */}
      <div className="flex-1 flex items-center justify-center min-h-0">
        <div className="scale-50 origin-center">{icon}</div>
      </div>

      {/* State */}
      {stateText && (
        <span
          className={`text-micro truncate max-w-full ${
            alert ? "font-semibold text-error" : "text-text-secondary"
          }`}
        >
          {stateText}
        </span>
      )}
      {/* Named by its text (title, state), the gesture said after it. */}
      {opens && <span className="sr-only">{`, ${t("dashboard.tap.sheet")}`}</span>}
    </button>
  );
}
