// Ported from Sowel ui/src/components/equipments/ThermostatCard.tsx (Sowel commit 5da84dc1, UI
// 1.87.0). Cuts (spec 069, decision D96): the full-size card and its mode selector and extras (the
// box shows the compact row only), and the power button (the card has none; a thermostat's own
// on/off is switched from its dashboard tile and the room's heating).
// What is kept: the inside temperature reading, the setpoint stepper and its commit pause.
import { useTranslation } from "react-i18next";
import { Thermometer } from "lucide-react";
import type { EquipmentWithDetails } from "../../types";
import { formatTemperature } from "../../lib/format";
import { SetpointStepper } from "./SetpointStepper";
import { resolveSetpoint } from "./setpoint";
import { useSetpointCommitDelay } from "../../hooks/useSetpointCommit";

interface ThermostatCardProps {
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  /**
   * Draw the room temperature beside the stepper (default). The zone's row draws it itself, as a
   * reading that gives way first (#1163).
   */
  withReadings?: boolean;
}

export function ThermostatCard({
  equipment,
  onExecuteOrder,
  withReadings = true,
}: ThermostatCardProps) {
  const { t } = useTranslation();
  const insideTempBinding = equipment.dataBindings.find((b) => b.alias === "temperature");
  // The setpoint has its own stepper (spec 196, slice 8a): one order after the last tap, the
  // requested value held until the device reports.
  const setpoint = resolveSetpoint(equipment);
  const commitDelay = useSetpointCommitDelay(equipment);
  const setpointOrder = setpoint.order;
  const commitSetpoint = (v: number) =>
    setpointOrder ? onExecuteOrder(setpointOrder, v) : Promise.resolve();
  const insideTemp = typeof insideTempBinding?.value === "number" ? insideTempBinding.value : null;

  return (
    <div className="flex items-center gap-2 flex-shrink-0" onClick={(e) => e.preventDefault()}>
      {withReadings && insideTemp !== null && <InsideTemp value={insideTemp} />}
      {withReadings && setpointOrder && setpoint.value !== null && insideTemp !== null && (
        <div className="w-px h-4 bg-border" />
      )}
      {setpointOrder && setpoint.value !== null && (
        <SetpointStepper
          size="sm"
          value={setpoint.value}
          min={setpoint.min}
          max={setpoint.max}
          step={setpoint.step}
          unit="°C"
          label={t("thermostat.target")}
          debounceMs={commitDelay}
          onCommit={commitSetpoint}
        />
      )}
    </div>
  );
}

/** The room temperature as the compact rows show it, or nothing when unbound. */
export function ThermostatInsideTemp({ equipment }: { equipment: EquipmentWithDetails }) {
  const value = equipment.dataBindings.find((b) => b.alias === "temperature")?.value;
  if (typeof value !== "number") return null;
  return <InsideTemp value={value} />;
}

function InsideTemp({ value }: { value: number }) {
  return (
    <span className="flex items-center gap-0.5 text-caption text-text-tertiary tabular-nums">
      <Thermometer size={11} strokeWidth={1.5} />
      {formatTemperature(value, { style: "compact" })}
    </span>
  );
}
