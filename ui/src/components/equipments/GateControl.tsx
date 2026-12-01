// Ported from Sowel ui/src/components/equipments/GateControl.tsx (commit e706a146), the classes and
// the layouts unchanged. Cuts (spec 091): the confirmation of a guarded gate (`useGuardedAction`)
// and the multi-action buttons (one per enum value): the box has neither, so a gate with an enum
// command has no button. The button names what the press does (open when closed, close when open,
// operate when the state is unknown), from the gate's virtual `state`.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { DoorOpen, DoorClosed, HelpCircle, Loader2 } from "lucide-react";
import type { EquipmentWithDetails } from "../../types";
import { gateActionOf, gateCommandOf, gateStateOf } from "../dashboard/gate-state";

interface GateControlProps {
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  compact?: boolean;
  /**
   * Compact only: draw the read-only state beside the control (default). The Maison row draws it
   * itself, as a reading that gives way first (#1163).
   */
  withReadings?: boolean;
}

/** The gate's state pill, as the compact rows show it. */
export function GateStateBadge({ equipment }: { equipment: EquipmentWithDetails }) {
  const { t } = useTranslation();
  const gateState = gateStateOf(equipment);
  return (
    <span
      className={`
        text-micro font-medium px-2 py-0.5 rounded-full flex-shrink-0
        ${
          gateState === "open" || gateState === "closed"
            ? "bg-border-light text-text-secondary"
            : "bg-text-tertiary/10 text-text-tertiary"
        }
      `}
    >
      {t(`controls.gate.${gateState}`)}
    </span>
  );
}

export function GateControl({
  equipment,
  onExecuteOrder,
  compact,
  withReadings = true,
}: GateControlProps) {
  const { t } = useTranslation();
  const [executing, setExecuting] = useState(false);
  const commandBinding = gateCommandOf(equipment);
  const gateState = gateStateOf(equipment);
  const action = gateActionOf(gateState);

  // The press sends no value: a boolean relay order takes it as "on" (an impulse).
  const handleCommand = async () => {
    if (executing || !commandBinding) return;
    setExecuting(true);
    try {
      await onExecuteOrder(commandBinding.alias, null);
    } finally {
      setExecuting(false);
    }
  };

  if (compact) {
    return (
      <div className="flex items-center gap-2" onClick={(e) => e.stopPropagation()}>
        {withReadings && <GateStateBadge equipment={equipment} />}
        {commandBinding && (
          <button
            onClick={(e) => {
              e.preventDefault();
              e.stopPropagation();
              void handleCommand();
            }}
            disabled={executing}
            className="p-2 rounded-sm transition-colors duration-150 cursor-pointer bg-border-light text-text-tertiary hover:bg-border hover:text-text-secondary disabled:opacity-50 disabled:cursor-not-allowed"
            title={t(`controls.gate.action.${action}`)}
            aria-label={t(`controls.gate.action.${action}`)}
          >
            {executing ? (
              <Loader2 size={16} strokeWidth={1.5} className="animate-spin" />
            ) : (
              <DoorOpen size={16} strokeWidth={1.5} />
            )}
          </button>
        )}
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <div className="flex items-center gap-3">
        <div
          className={`
            w-10 h-10 rounded-md flex items-center justify-center
            ${
              gateState === "open" || gateState === "closed"
                ? "bg-border-light text-text-secondary"
                : "bg-text-tertiary/10 text-text-tertiary"
            }
          `}
        >
          {gateState === "open" ? (
            <DoorOpen size={22} strokeWidth={1.5} />
          ) : gateState === "closed" ? (
            <DoorClosed size={22} strokeWidth={1.5} />
          ) : (
            <HelpCircle size={22} strokeWidth={1.5} />
          )}
        </div>
        <div className="text-lead font-medium text-text">{t(`controls.gate.${gateState}`)}</div>
      </div>
      {commandBinding && (
        <div className="flex items-center gap-2">
          <button
            onClick={() => void handleCommand()}
            disabled={executing}
            className="flex items-center gap-2 px-4 py-2 rounded-sm text-small font-medium transition-colors duration-150 bg-border-light text-text-secondary hover:bg-border hover:text-text disabled:opacity-50"
          >
            <DoorOpen size={16} strokeWidth={1.5} />
            {executing ? "..." : t(`controls.gate.action.${action}`)}
          </button>
        </div>
      )}
    </div>
  );
}
