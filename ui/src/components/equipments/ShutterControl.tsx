// Ported from Sowel ui/src/components/equipments/ShutterControl.tsx (Sowel commit 5da84dc1, UI
// 1.87.0). Cuts (spec 069): the awning, the pool cover and the door (the box has the shutter
// only: no door pill, vertical arrows) and the full-size layout (the box shows the compact one,
// in the zone's rows). Type changes for Preact: `React.MouseEvent` is `MouseEvent`,
// `e.target.value` is `e.currentTarget.value`.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronUp, ChevronDown, Square } from "lucide-react";
import type { EquipmentWithDetails } from "../../types";
import { useSliderOverride } from "../../hooks/useSliderOverride";
import { formatPercent } from "../../lib/format";
import { allSupportStop } from "./bindingUtils";

interface ShutterControlProps {
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  /**
   * Draw the read-only state beside the controls (default). The zone's row draws it itself, as a
   * reading that gives way first (#1163).
   */
  withReadings?: boolean;
}

/**
 * The compact state pill: Ouvert / Fermé at the ends of the travel, the percentage in between.
 * Nothing when the position is unknown. `position` overrides the reported one while the slider
 * is being dragged.
 */
export function ShutterStatePill({
  equipment,
  position: positionOverride,
}: {
  equipment: EquipmentWithDetails;
  position?: number | null;
}) {
  const { t } = useTranslation();
  const binding = equipment.dataBindings.find(
    (db) => db.category === "shutter_position" || db.alias === "position",
  );
  const position =
    positionOverride !== undefined
      ? positionOverride
      : binding && typeof binding.value === "number"
        ? binding.value
        : null;

  if (position === null) return null;
  if (position === 100) {
    return (
      <span className="text-micro font-semibold text-text-secondary px-[7px] py-[1px] rounded-full bg-border-light">
        {t("controls.opened")}
      </span>
    );
  }
  if (position === 0) {
    return (
      <span className="text-micro font-semibold text-shutter-500 px-[7px] py-[1px] rounded-full bg-shutter-50">
        {t("controls.closed")}
      </span>
    );
  }
  return (
    <span className="text-micro text-text-tertiary tabular-nums w-8 text-right">
      {formatPercent(position)}
    </span>
  );
}

export function ShutterControl({
  equipment,
  onExecuteOrder,
  withReadings = true,
}: ShutterControlProps) {
  const { t } = useTranslation();
  const [executing, setExecuting] = useState(false);
  const slider = useSliderOverride();

  const positionBinding = equipment.dataBindings.find(
    (db) => db.category === "shutter_position" || db.alias === "position",
  );
  const devicePosition =
    positionBinding && typeof positionBinding.value === "number" ? positionBinding.value : null;

  const position = slider.displayValue(devicePosition);

  // Resolve the move + position-set bindings by category first, falling back to the conventional
  // alias (`state`, `position`) and finally to any shutter-flavoured key.
  const moveBinding =
    equipment.orderBindings.find(
      (ob) => ob.category === "pool_cover_move" || ob.category === "shutter_move",
    ) ??
    equipment.orderBindings.find((ob) => ob.alias === "state" || /shutter\d*_state/.test(ob.alias));
  const positionOrderBinding =
    equipment.orderBindings.find((ob) => ob.category === "set_shutter_position") ??
    equipment.orderBindings.find(
      (ob) => ob.alias === "position" || /shutter\d*_position/.test(ob.alias),
    );

  const hasState = !!moveBinding;
  const hasPositionOrder = !!positionOrderBinding;
  // Some bridges cannot stop a shutter mid-travel: the integration signals "no real stop" by
  // omitting "STOP" from the move order's enumValues; undefined keeps the Stop button.
  const hasStop = allSupportStop([equipment]);

  const handleCommand = async (command: "OPEN" | "STOP" | "CLOSE", e?: MouseEvent) => {
    e?.preventDefault();
    e?.stopPropagation();
    if (executing || !moveBinding) return;
    setExecuting(true);
    try {
      const enumMatch = moveBinding.enumValues?.find((v) => v.toUpperCase() === command);
      await onExecuteOrder(moveBinding.alias, enumMatch ?? command);
    } finally {
      setExecuting(false);
    }
  };

  const handlePositionCommit = () => {
    if (!positionOrderBinding) return;
    slider.onCommit((v) => onExecuteOrder(positionOrderBinding.alias, v));
  };

  // Layout: slider (80px), state pill, 3 bordered 24x24 buttons.
  const sttClass =
    "w-[24px] h-[24px] inline-flex items-center justify-center border border-border-light bg-surface text-text-tertiary rounded-sm transition-colors duration-150 cursor-pointer hover:bg-shutter-50 hover:text-shutter-500 hover:border-shutter-500 disabled:opacity-50 disabled:cursor-not-allowed";
  return (
    <div className="flex items-center gap-2 flex-shrink-0" onClick={(e) => e.preventDefault()}>
      {hasPositionOrder && position !== null && (
        <input
          type="range"
          min={0}
          max={100}
          value={position}
          aria-label={t("controls.position")}
          onPointerDown={(e) => {
            e.stopPropagation();
            slider.onStart();
          }}
          onChange={(e) => {
            e.stopPropagation();
            slider.onChange(Number(e.currentTarget.value));
          }}
          onMouseUp={handlePositionCommit}
          onTouchEnd={handlePositionCommit}
          onClick={(e) => e.stopPropagation()}
          className="hidden sm:block w-[80px]"
          style={{ "--fill-pct": `${position}%`, "--fill-color": "var(--shutter-500)" }}
        />
      )}
      {withReadings && <ShutterStatePill equipment={equipment} position={position} />}
      {hasState && (
        <>
          {/* Without the pill, the separator follows the slider only, which phones do not show. */}
          {withReadings ? (
            <div className="w-px h-5 bg-border" />
          ) : (
            hasPositionOrder &&
            position !== null && <div className="hidden sm:block w-px h-5 bg-border" />
          )}
          <div className="inline-flex items-center gap-[2px]">
            <button
              onClick={(e) => handleCommand("OPEN", e)}
              disabled={executing}
              className={sttClass}
              title={t("controls.open")}
              aria-label={t("controls.open")}
            >
              <ChevronUp size={10} strokeWidth={2} />
            </button>
            {hasStop && (
              <button
                onClick={(e) => handleCommand("STOP", e)}
                disabled={executing}
                className={sttClass}
                title={t("controls.stop")}
                aria-label={t("controls.stop")}
              >
                <Square size={9} strokeWidth={0} fill="currentColor" />
              </button>
            )}
            <button
              onClick={(e) => handleCommand("CLOSE", e)}
              disabled={executing}
              className={sttClass}
              title={t("controls.close")}
              aria-label={t("controls.close")}
            >
              <ChevronDown size={10} strokeWidth={2} />
            </button>
          </div>
        </>
      )}
    </div>
  );
}
