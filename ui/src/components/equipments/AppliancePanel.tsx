// Ported from Sowel ui/src/components/equipments/AppliancePanel.tsx (origin/main), cut (spec 091):
// the job phase, the progress bar, the remaining time (no Solite device produces them) and the
// energy line (no surface of the box reads `energy`); the panel shows the state and the power.
import { useTranslation } from "react-i18next";
import { WashingMachine } from "lucide-react";
import type { EquipmentWithDetails } from "../../types";
import { formatPower } from "../../lib/format";
import { applianceIsOn, applianceState, applianceStateLabelKey } from "../../lib/appliance";
import { resolvePowerReading } from "../../lib/power-reading";

interface AppliancePanelProps {
  equipment: EquipmentWithDetails;
}

export function AppliancePanel({ equipment }: AppliancePanelProps) {
  const { t } = useTranslation();
  const isOn = applianceIsOn(equipment.dataBindings);
  const state = applianceState(equipment.dataBindings) ?? "off";
  const stateLabelKey = applianceStateLabelKey(state);
  const power = resolvePowerReading(
    equipment,
    equipment.dataBindings.find((b) => b.alias === "power"),
  );
  const isRunning = state === "running";
  const isPaused = state === "paused";

  return (
    <div className="card p-4 mb-6">
      <h3 className="text-body font-semibold text-text mb-4">
        <WashingMachine size={16} strokeWidth={1.5} className="inline mr-2 text-text-tertiary" />
        {t("equipments.values")}
      </h3>
      {!isOn || state === "off" ? (
        <div className="text-center py-6">
          <WashingMachine
            size={40}
            strokeWidth={1}
            className="mx-auto mb-2 text-text-tertiary/30"
          />
          <span className="text-body text-text-tertiary">{t("controls.off")}</span>
        </div>
      ) : (
        <div className="flex items-center gap-3">
          <span
            className={`text-small font-semibold px-3 py-1 rounded-full ${
              isRunning
                ? "bg-active-bg text-active-ink"
                : isPaused
                  ? "bg-warning/10 text-warning-ink"
                  : "bg-border-light text-text-secondary"
            }`}
          >
            {stateLabelKey ? t(stateLabelKey) : state === "off" ? t("controls.on") : state}
          </span>
          {power.watts !== null && (
            <span className="text-body tabular-nums text-text">{formatPower(power.watts)}</span>
          )}
        </div>
      )}
    </div>
  );
}
