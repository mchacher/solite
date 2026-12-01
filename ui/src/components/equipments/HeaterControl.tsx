// Subset of Sowel ui/src/components/equipments/HeaterControl.tsx (Sowel commit 5da84dc1, UI
// 1.87.0), spec 084: the relay wiring (`RelayHeaterControl`, ON = eco, OFF = comfort) and
// `HeaterModeBadge`, with their markup unchanged. Cut: the pilot-wire branch (`PilotWireModes`,
// `PilotWireSelect`, `usePilotWireOrder`): no device of Solite produces a pilot-wire mode. Changes
// for Preact 11's types: `React.MouseEvent` is `MouseEvent`.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Flame, Snowflake, Loader2 } from "lucide-react";
import type { EquipmentWithDetails } from "../../types";
import { resolveHeaterState, type HeaterState } from "../../lib/heater-contract";
import { heaterModeKey, heaterModeTint } from "./heaterMode";
import { findOrderByCategory } from "./bindingUtils";

interface HeaterControlProps {
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  compact?: boolean;
  /**
   * Compact only: draw the read-only state beside the control (default). The
   * Maison row draws it itself, as a reading that gives way first (#1163).
   */
  withReadings?: boolean;
}

function stateOf(equipment: EquipmentWithDetails): HeaterState {
  return resolveHeaterState(equipment.dataBindings);
}

/** The mode pill, as the compact rows show it. */
export function HeaterModeBadge({ equipment }: { equipment: EquipmentWithDetails }) {
  const { t } = useTranslation();
  const state = stateOf(equipment);
  return (
    <span
      className={`text-micro font-medium px-2 py-0.5 rounded-full flex-shrink-0 ${heaterModeTint(state)}`}
    >
      {t(heaterModeKey(state.mode))}
    </span>
  );
}

export function HeaterControl({
  equipment,
  onExecuteOrder,
  compact,
  withReadings = true,
}: HeaterControlProps) {
  const { t } = useTranslation();
  const [executing, setExecuting] = useState(false);

  // Fil pilote convention: relay ON = éco, relay OFF = confort. No reading is
  // unknown (#1331): shown as such, and a tap puts the heater in comfort.
  const mode = stateOf(equipment).mode;
  const isOn = mode === "eco";
  const isComfort = mode === "comfort";

  // Category-first resolver: heater toggle is `toggle_power` / `light_toggle`
  // depending on the underlying device, with alias fallback for older
  // bindings (spec 110).
  const toggleBinding = findOrderByCategory(
    equipment.orderBindings,
    ["toggle_power", "light_toggle"],
    ["state"],
  );
  const hasToggle =
    !!toggleBinding && (toggleBinding.type === "enum" || toggleBinding.type === "boolean");

  const setRelayMode = async (target: "comfort" | "eco") => {
    if (executing || !toggleBinding) return;
    setExecuting(true);
    try {
      const onVal = toggleBinding.enumValues?.find((v) => /^on$/i.test(v)) ?? "ON";
      const offVal = toggleBinding.enumValues?.find((v) => /^off$/i.test(v)) ?? "OFF";
      await onExecuteOrder(toggleBinding.alias, target === "eco" ? onVal : offVal);
    } finally {
      setExecuting(false);
    }
  };

  const handleToggle = async (e?: MouseEvent) => {
    e?.preventDefault();
    e?.stopPropagation();
    await setRelayMode(isComfort ? "eco" : "comfort");
  };

  if (compact) {
    return (
      <div className="flex items-center gap-2" onClick={(e) => e.stopPropagation()}>
        {withReadings && <HeaterModeBadge equipment={equipment} />}

        {/* Toggle button */}
        {hasToggle && (
          <button
            onClick={handleToggle}
            disabled={executing}
            className={`
              p-1.5 rounded-sm transition-colors duration-150 cursor-pointer
              ${
                isComfort
                  ? "bg-heat/10 text-heat hover:bg-heat/20"
                  : isOn
                    ? "bg-primary/10 text-primary hover:bg-primary/20"
                    : "bg-border-light text-text-secondary hover:bg-border"
              }
              disabled:opacity-50 disabled:cursor-not-allowed
            `}
            title={isComfort ? t("controls.heater.switchEco") : t("controls.heater.switchComfort")}
          >
            {executing ? (
              <Loader2 size={14} strokeWidth={1.5} className="animate-spin" />
            ) : isOn ? (
              <Snowflake size={14} strokeWidth={1.5} />
            ) : (
              <Flame size={14} strokeWidth={1.5} />
            )}
          </button>
        )}
      </div>
    );
  }

  // Full view
  return (
    <div className="space-y-4">
      {/* State display */}
      <div className="flex items-center gap-3">
        <div
          className={`
            w-10 h-10 rounded-md flex items-center justify-center
            ${heaterModeTint(stateOf(equipment))}
          `}
        >
          {isOn ? <Snowflake size={22} strokeWidth={1.5} /> : <Flame size={22} strokeWidth={1.5} />}
        </div>
        <div>
          <div className="text-lead font-medium text-text">{t(heaterModeKey(mode))}</div>
          {mode !== null && (
            <div className="text-caption text-text-tertiary">
              {isOn ? t("controls.heater.relayOn") : t("controls.heater.relayOff")}
            </div>
          )}
        </div>
      </div>

      {/* #1331 — no reading: both modes, chosen explicitly. */}
      {hasToggle && mode === null && (
        <div className="flex gap-2">
          <button
            onClick={() => void setRelayMode("comfort")}
            disabled={executing}
            className="flex items-center gap-2 px-4 py-2 rounded-sm text-small font-medium transition-colors duration-150 bg-heat/10 text-heat hover:bg-heat/20 disabled:opacity-50"
          >
            <Flame size={16} strokeWidth={1.5} /> {t("controls.heater.comfort")}
          </button>
          <button
            onClick={() => void setRelayMode("eco")}
            disabled={executing}
            className="flex items-center gap-2 px-4 py-2 rounded-sm text-small font-medium transition-colors duration-150 bg-primary/10 text-primary hover:bg-primary/20 disabled:opacity-50"
          >
            <Snowflake size={16} strokeWidth={1.5} /> {t("controls.heater.eco")}
          </button>
        </div>
      )}

      {/* Toggle button */}
      {hasToggle && mode !== null && (
        <button
          onClick={handleToggle}
          disabled={executing}
          className={`
            flex items-center gap-2 px-4 py-2 rounded-sm text-small font-medium
            transition-colors duration-150
            ${
              isComfort
                ? "bg-primary/10 text-primary hover:bg-primary/20"
                : "bg-heat/10 text-heat hover:bg-heat/20"
            }
            disabled:opacity-50
          `}
        >
          {isComfort ? (
            <>
              <Snowflake size={16} strokeWidth={1.5} /> {t("controls.heater.switchEco")}
            </>
          ) : (
            <>
              <Flame size={16} strokeWidth={1.5} /> {t("controls.heater.switchComfort")}
            </>
          )}
        </button>
      )}
    </div>
  );
}
