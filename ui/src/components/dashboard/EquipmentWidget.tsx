// Ported from Sowel ui/src/components/dashboard/EquipmentWidget.tsx (commit e706a146), the classes
// and the layouts unchanged. Ported tiles: the light, the shutter (also serving the awning, the
// door and the pool cover), the thermostat, the sensor (the button reads as a sensor), the switch
// (through the presentation descriptor, which also serves the water heater, the heater, the water
// valve and the pool pump), the energy meters, the appliance, the gate (state pill and one button)
// the ventilation (spec 094, a fan, its speed and the three buttons) and the generic tile. Cuts: solar panel, UPS, cars and chargers, weather and forecast,
// camera, the timed tile (the box has no timed command), the pool heat pump branch, the gate's
// confirmation and multi-action buttons, and the battery alerts store (the hook's `batteryAlert`
// is always empty).
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Power,
  Loader2,
  ChevronUp,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Square,
  Fan,
} from "lucide-react";
import type { DashboardWidget, EquipmentWithDetails } from "../../types";
import { useEquipmentState, formatValue } from "../equipments/useEquipmentState";
import { doorState, isDoorOpenForCount } from "../../lib/door-state";
import { findOrderByCategory, relayValue } from "../equipments/bindingUtils";
import { useSliderOverride } from "../../hooks/useSliderOverride";
import { useSetpointCommitDelay } from "../../hooks/useSetpointCommit";
import { SetpointStepper } from "../equipments/SetpointStepper";
import { resolveSetpoint, setpointLevel } from "../equipments/setpoint";
import { SensorValues } from "../equipments/SensorValues";
import { VmcControl } from "../equipments/VmcControl";
import { vmcSpeedOf } from "../equipments/vmcSpeed";
import { thermostatPowerStateBinding } from "../../lib/thermostat-state";
import { formatTemperature, EMPTY } from "../../lib/format";
import { brightnessPercent, brightnessScale } from "../../lib/brightness";
import { dimmerSends, lightIsOn, sendAll, switchSends } from "../../lib/light-modules";
import {
  LightBulbIcon,
  ShutterWidgetIcon,
  AwningWidgetIcon,
  GarageDoorIcon,
  GateWidgetIcon,
  SlidingGateIcon,
  PoolCoverIcon,
  ThermometerIcon,
  MultiSensorIcon,
} from "./WidgetIcons";
import { doorWordPill } from "../equipments/door-pill";
import { gateActionOf, gateCommandOf, gateStateOf } from "./gate-state";
import { WidgetCard } from "./WidgetCard";
import { TileEquipmentContext } from "./tile-equipment-context";
import { renderWidgetStateIcon, shutterLevel } from "./widget-icons";
import { resolveWidgetPresentation } from "./presentation/resolveWidgetPresentation";
import { PresentationWidget } from "./presentation/PresentationWidget";

interface EquipmentWidgetProps {
  widget: DashboardWidget;
  equipment: EquipmentWithDetails;
  /** Zone qualifier (spec 139), set only when a homonym shares the dashboard. */
  equipmentZone?: string;
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>;
  /** Dashboard in edit mode: tiles are drag/rename targets then, so the tap-to-toggle is off. */
  editMode?: boolean;
}

/**
 * Spec 188: every tile names its equipment to the shared `WidgetCard` shell,
 * which draws the title link and the mode pills of the recipes driving it.
 */
export function EquipmentWidget(props: EquipmentWidgetProps) {
  return (
    <TileEquipmentContext.Provider value={props.equipment.id}>
      <EquipmentWidgetBody {...props} />
    </TileEquipmentContext.Provider>
  );
}

function EquipmentWidgetBody({
  widget,
  equipment,
  equipmentZone,
  onExecuteOrder,
  editMode,
}: EquipmentWidgetProps) {
  const { t } = useTranslation();
  // The hook counts the button as a sensor, as Sowel's: it gets the sensor tile.
  const { isLight, isShutterFamily, isGate, isPoolCover, isThermostat, isSensor } =
    useEquipmentState(equipment);

  // A hand-picked label replaces the whole thing, zone line included: the user
  // named this card themselves, so we have nothing left to disambiguate.
  const label = widget.label || equipment.name;
  const sublabel = widget.label ? undefined : equipmentZone;
  const execOrder = (alias: string, value: unknown) => onExecuteOrder(equipment.id, alias, value);

  // Spec 149: migrated types (the switch) render their presentation descriptor through the
  // shared shell; a null descriptor falls through to the per-type path.
  const presentation = resolveWidgetPresentation(widget, equipment, t);
  if (presentation)
    return (
      <PresentationWidget
        label={label}
        sublabel={sublabel}
        equipment={equipment}
        presentation={presentation}
        onExecuteOrder={execOrder}
        editMode={editMode}
      />
    );

  if (isLight)
    return (
      <LightEquipmentWidget
        label={label}
        sublabel={sublabel}
        equipment={equipment}
        onExecuteOrder={execOrder}
        iconKey={widget.icon}
        editMode={editMode}
      />
    );
  if (equipment.type === "vmc")
    return (
      <VmcEquipmentWidget
        label={label}
        sublabel={sublabel}
        equipment={equipment}
        onExecuteOrder={execOrder}
        iconKey={widget.icon}
      />
    );
  if (isGate)
    return (
      <GateEquipmentWidget
        label={label}
        sublabel={sublabel}
        equipment={equipment}
        onExecuteOrder={execOrder}
        iconKey={widget.icon}
        editMode={editMode}
      />
    );
  if (isPoolCover)
    return (
      <PoolCoverEquipmentWidget
        label={label}
        sublabel={sublabel}
        equipment={equipment}
        onExecuteOrder={execOrder}
        iconKey={widget.icon}
      />
    );
  // The awning and the door share the shutter's tile: its drawing and words change.
  if (isShutterFamily)
    return (
      <ShutterEquipmentWidget
        label={label}
        sublabel={sublabel}
        equipment={equipment}
        onExecuteOrder={execOrder}
        iconKey={widget.icon}
      />
    );
  if (isThermostat)
    return (
      <ThermostatEquipmentWidget
        label={label}
        sublabel={sublabel}
        equipment={equipment}
        onExecuteOrder={execOrder}
        iconKey={widget.icon}
      />
    );
  if (isSensor)
    return (
      <SensorEquipmentWidget
        label={label}
        sublabel={sublabel}
        equipment={equipment}
        iconKey={widget.icon}
        visibleBindings={widget.config?.visibleBindings}
      />
    );

  return <GenericEquipmentWidget label={label} sublabel={sublabel} equipment={equipment} />;
}

// ============================================================
// Shared widget card shell lives in WidgetCard.tsx (spec 098).
// ============================================================
// Light equipment widget
// ============================================================

function LightEquipmentWidget({
  label,
  sublabel,
  equipment,
  onExecuteOrder,
  iconKey,
  editMode,
}: {
  label: string;
  sublabel?: string;
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  iconKey?: string;
  /** Edit mode disables the tap-to-toggle so the tile can be dragged and renamed. */
  editMode?: boolean;
}) {
  const { t } = useTranslation();
  const [executing, setExecuting] = useState(false);
  const slider = useSliderOverride();

  const stateBinding = equipment.dataBindings.find(
    (db) => db.alias === "state" || db.category === "light_state",
  );
  // A light on several modules is on when one of them is (spec 122).
  const relay = lightIsOn(equipment) ?? relayValue(stateBinding?.value);
  const isOn = relay === true;

  const brightnessBinding = equipment.dataBindings.find(
    (db) => db.alias === "brightness" || db.category === "light_brightness",
  );
  const deviceBrightness =
    brightnessBinding && typeof brightnessBinding.value === "number"
      ? brightnessBinding.value
      : null;
  const brightness = slider.displayValue(deviceBrightness);
  // Issue #933: the dimmer's declared range; Zigbee's only when none is declared.
  const brightnessOrder = findOrderByCategory(
    equipment.orderBindings,
    ["set_brightness"],
    ["brightness"],
  );
  const scale = brightnessScale(brightnessOrder);
  const brightnessPct = brightness !== null ? brightnessPercent(brightness, scale) : null;

  const isDimmable = equipment.type === "light_dimmable" || equipment.type === "light_color";

  const toggleBinding = equipment.orderBindings.find(
    (ob) => ob.type === "boolean" || (ob.alias === "state" && ob.type === "enum"),
  );
  const hasToggle = !!toggleBinding;

  const handleToggle = async () => {
    if (executing || !toggleBinding) return;
    setExecuting(true);
    try {
      const alias = toggleBinding.alias;
      const onVal = toggleBinding.enumValues?.find((v) => /^on$/i.test(v)) ?? "ON";
      const offVal = toggleBinding.enumValues?.find((v) => /^off$/i.test(v)) ?? "OFF";
      const value =
        toggleBinding.type === "boolean" && alias !== "state" ? !isOn : isOn ? offVal : onVal;
      await sendAll(switchSends(equipment, { alias, value }, !isOn), onExecuteOrder);
    } finally {
      setExecuting(false);
    }
  };

  const handleBrightnessCommit = () =>
    slider.onCommit((v) =>
      sendAll(
        dimmerSends(equipment, { alias: brightnessOrder?.alias ?? "brightness", value: v }),
        onExecuteOrder,
      ),
    );

  const canToggle = hasToggle && equipment.enabled;

  return (
    <WidgetCard
      label={label}
      sublabel={sublabel}
      onClick={canToggle && !editMode ? () => void handleToggle() : undefined}
    >
      {/* Zone 2: Picto + Etat horizontal */}
      <div className="grid grid-cols-[1fr_auto_1fr] items-center h-[104px] my-auto">
        <div />
        {renderWidgetStateIcon(iconKey, <LightBulbIcon on={isOn} />)}
        <div className="flex items-center gap-2 pl-2">
          {isDimmable && brightness !== null ? (
            <>
              <input
                type="range"
                min={scale.min}
                max={scale.max}
                value={brightness}
                onPointerDown={slider.onStart}
                onChange={(e) => slider.onChange(Number(e.currentTarget.value))}
                onMouseUp={handleBrightnessCommit}
                onTouchEnd={handleBrightnessCommit}
                className="h-[60px] slider-active slider-slim slider-vertical"
                style={{ writingMode: "vertical-lr", direction: "rtl" }}
              />
              <div className="flex items-baseline gap-0.5">
                <span className="text-lead font-semibold text-text tabular-nums leading-none">
                  {brightnessPct}
                </span>
                <span className="text-caption font-medium text-text-tertiary">%</span>
              </div>
            </>
          ) : (
            <span
              className={`text-caption font-medium px-2.5 py-0.5 rounded-full ${
                isOn ? "bg-active-bg text-active-ink" : "bg-border-light text-text-tertiary"
              }`}
            >
              {relay === null ? EMPTY : isOn ? t("controls.on") : t("controls.off")}
            </span>
          )}
        </div>
      </div>

      {/* Zone 3: Bouton, toggle */}
      {canToggle && (
        <div className="flex justify-center gap-3 mt-auto pt-1">
          <button
            onClick={handleToggle}
            disabled={executing}
            className={`w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-primary/40 hover:text-primary hover:bg-primary/5 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed ${
              isOn ? "!border-active !text-active-ink !bg-active-bg" : ""
            }`}
            title={isOn ? t("controls.turnOff") : t("controls.turnOn")}
          >
            {executing ? (
              <Loader2 size={16} className="animate-spin" />
            ) : (
              <Power size={16} strokeWidth={1.5} />
            )}
          </button>
        </div>
      )}
    </WidgetCard>
  );
}

// ============================================================
// Shutter equipment widget
// ============================================================

function ShutterEquipmentWidget({
  label,
  sublabel,
  equipment,
  onExecuteOrder,
  iconKey,
}: {
  label: string;
  sublabel?: string;
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  iconKey?: string;
}) {
  const { t } = useTranslation();
  const [executing, setExecuting] = useState(false);
  const slider = useSliderOverride();

  const isAwning = equipment.type === "awning";
  // Sowel's spec 190: a door draws the garage-door picto and its own state pill.
  const isDoor = equipment.type === "door";
  const doorPill = doorWordPill(equipment);
  const doorOpen = isDoor && isDoorOpenForCount(doorState(equipment.dataBindings));

  const positionBinding = equipment.dataBindings.find((db) => db.category === "shutter_position");
  const devicePosition =
    positionBinding && typeof positionBinding.value === "number" ? positionBinding.value : null;
  const position = slider.displayValue(devicePosition);

  // Category-first resolver, mirrors the detail variant (spec 110).
  // Without this, manually re-bound shutters (alias = device key) lose the
  // command buttons.
  const moveBinding = findOrderByCategory(
    equipment.orderBindings,
    ["pool_cover_move", "shutter_move"],
    ["state"],
    [/^shutter\d*_state$/],
  );
  const hasState = !!moveBinding;
  // Some bridges cannot actually stop the shutter mid-travel. The integration
  // signals this by omitting "STOP" from the move order's enumValues.
  const hasStop =
    !moveBinding?.enumValues || moveBinding.enumValues.some((v) => v.toUpperCase() === "STOP");
  const level = position !== null ? shutterLevel(position) : null;

  // Awning vocabulary (mirrors ShutterControl): OPEN retracts and CLOSE extends (deploys); position
  // 0 is retracted and 100 deployed. A door says open and closed in its own words.
  const pillAtHundred = isAwning
    ? t("controls.deployed")
    : isDoor
      ? t("controls.doorOpen")
      : t("controls.opened");
  const pillAtZero = isAwning
    ? t("controls.retracted")
    : isDoor
      ? t("controls.doorClosed")
      : t("controls.closed");
  const openTitle = isAwning ? t("controls.retract") : t("controls.open");
  const closeTitle = isAwning ? t("controls.extend") : t("controls.close");

  const handleCommand = async (command: "OPEN" | "STOP" | "CLOSE") => {
    if (executing || !moveBinding) return;
    setExecuting(true);
    try {
      const enumMatch = moveBinding.enumValues?.find((v) => v.toUpperCase() === command);
      await onExecuteOrder(moveBinding.alias, enumMatch ?? command);
    } finally {
      setExecuting(false);
    }
  };

  return (
    <WidgetCard label={label} sublabel={sublabel}>
      {/* Zone 2: Picto + Etat horizontal */}
      <div className="grid grid-cols-[1fr_auto_1fr] items-center h-[104px] my-auto">
        <div />
        {renderWidgetStateIcon(
          iconKey,
          isAwning ? (
            <AwningWidgetIcon deployed={position !== null && position > 0} />
          ) : isDoor ? (
            <GarageDoorIcon open={doorOpen} />
          ) : (
            <ShutterWidgetIcon level={level} />
          ),
        )}
        <div className="pl-2">
          {doorPill ? (
            <span className={`text-small font-medium px-2 py-0.5 rounded-sm ${doorPill.className}`}>
              {t(doorPill.key)}
            </span>
          ) : position === null ? (
            <span className="text-lead text-text-tertiary">{"\u2013"}</span>
          ) : position === 100 ? (
            <span className="text-small font-medium text-text-secondary px-2 py-0.5 rounded-sm bg-border-light">
              {pillAtHundred}
            </span>
          ) : position === 0 ? (
            <span className="text-small font-medium text-text-secondary px-2 py-0.5 rounded-sm bg-border-light">
              {pillAtZero}
            </span>
          ) : (
            <div className="flex items-baseline gap-0.5">
              <span className="text-lead font-semibold text-text tabular-nums leading-none">
                {position}
              </span>
              <span className="text-caption font-medium text-text-tertiary">%</span>
            </div>
          )}
        </div>
      </div>

      {/* Zone 3: Bouton, up/stop/down */}
      {hasState && equipment.enabled && (
        <div className="flex justify-center gap-3 mt-auto pt-1">
          <button
            onClick={() => handleCommand("OPEN")}
            disabled={executing}
            className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-primary/40 hover:text-primary hover:bg-primary/5 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
            title={openTitle}
          >
            {executing ? (
              <Loader2 size={16} className="animate-spin" />
            ) : (
              <ChevronUp size={16} strokeWidth={2} />
            )}
          </button>
          {hasStop && (
            <button
              onClick={() => handleCommand("STOP")}
              disabled={executing}
              className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-text-tertiary hover:text-text hover:bg-border-light active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
              title={t("controls.stop")}
            >
              <Square size={11} strokeWidth={2.5} />
            </button>
          )}
          <button
            onClick={() => handleCommand("CLOSE")}
            disabled={executing}
            className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-primary/40 hover:text-primary hover:bg-primary/5 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
            title={closeTitle}
          >
            <ChevronDown size={16} strokeWidth={2} />
          </button>
        </div>
      )}
    </WidgetCard>
  );
}

// ============================================================
// VMC equipment widget (spec 153)
// ============================================================

function VmcEquipmentWidget({
  label,
  sublabel,
  equipment,
  onExecuteOrder,
  iconKey,
}: {
  label: string;
  sublabel?: string;
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  iconKey?: string;
}) {
  const { t } = useTranslation();
  const speed = vmcSpeedOf(equipment);
  const running = speed === "v1" || speed === "v2";
  const speedLabel =
    speed === "v2"
      ? t("equipments.vmc.v2")
      : speed === "v1"
        ? t("equipments.vmc.v1")
        : t("equipments.vmc.off");

  return (
    <WidgetCard label={label} sublabel={sublabel}>
      <div className="grid grid-cols-[1fr_auto_1fr] items-center h-[104px] my-auto">
        <div />
        {renderWidgetStateIcon(
          iconKey,
          <Fan
            size={44}
            strokeWidth={1.2}
            className={running ? "text-primary" : "text-text-tertiary"}
          />,
        )}
        <div className="flex flex-col items-start gap-1 pl-2">
          <span
            className={`text-caption font-medium px-2.5 py-0.5 rounded-full ${
              running ? "bg-active-bg text-active-ink" : "bg-border-light text-text-tertiary"
            }`}
          >
            {speedLabel}
          </span>
        </div>
      </div>

      {equipment.enabled && (
        <div className="mt-auto pt-1">
          <VmcControl equipment={equipment} onExecuteOrder={onExecuteOrder} compact />
        </div>
      )}
    </WidgetCard>
  );
}

// ============================================================
// Gate equipment widget
// ============================================================

const GATE_ICON_MAP: Record<string, typeof GateWidgetIcon> = {
  gate: GateWidgetIcon,
  sliding_gate: SlidingGateIcon,
  garage_door: GarageDoorIcon,
};

function GateEquipmentWidget({
  label,
  sublabel,
  equipment,
  onExecuteOrder,
  iconKey,
  editMode,
}: {
  label: string;
  sublabel?: string;
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  iconKey?: string;
  /** Edit mode disables the tap-to-act so the tile can be dragged and renamed. */
  editMode?: boolean;
}) {
  const { t } = useTranslation();
  const [executing, setExecuting] = useState(false);

  const gateState = gateStateOf(equipment);
  const isOpen = gateState === "open";
  // One boolean command and an enabled gate: a press sends it with no value (an impulse). An order
  // of another type (the multi-action gate) and a disabled gate have no button.
  const commandBinding = gateCommandOf(equipment);

  const press = async () => {
    if (executing || !commandBinding) return;
    setExecuting(true);
    try {
      await onExecuteOrder(commandBinding.alias, null);
    } finally {
      setExecuting(false);
    }
  };

  const IconComp = (iconKey && GATE_ICON_MAP[iconKey]) || GateWidgetIcon;

  return (
    <WidgetCard
      label={label}
      sublabel={sublabel}
      onClick={commandBinding && !editMode ? () => void press() : undefined}
    >
      {/* Icon centered */}
      <div className="flex-1 flex items-center justify-center">
        {executing ? (
          <Loader2 size={32} className="animate-spin text-text-tertiary" />
        ) : (
          <IconComp open={isOpen} />
        )}
      </div>

      {/* State text: open and closed are neutral, the word says it. */}
      <div className="flex justify-center mt-auto pt-1">
        <span
          className={`text-caption font-medium px-2.5 py-0.5 rounded-full ${
            isOpen || gateState === "closed"
              ? "bg-border-light text-text-secondary"
              : "bg-text-tertiary/10 text-text-tertiary"
          }`}
        >
          {t(`controls.gate.${gateState}`)}
        </span>
      </div>

      {/* The card acts on a click, but a visible button says what it does and gives the keyboard a
          way in. */}
      {commandBinding && !editMode && (
        <div className="flex justify-center mt-1 pt-1">
          <button
            onClick={() => void press()}
            disabled={executing}
            className="h-8 px-3 flex items-center justify-center rounded-sm text-caption font-medium transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-primary/40 hover:text-primary hover:bg-primary/5 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
          >
            {t(`controls.gate.action.${gateActionOf(gateState)}`)}
          </button>
        </div>
      )}
    </WidgetCard>
  );
}

// ============================================================
// Pool cover equipment widget
// ============================================================

function PoolCoverEquipmentWidget({
  label,
  sublabel,
  equipment,
  onExecuteOrder,
  iconKey,
}: {
  label: string;
  sublabel?: string;
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  iconKey?: string;
}) {
  const { t } = useTranslation();
  const [executing, setExecuting] = useState(false);
  const slider = useSliderOverride();

  // By binding category, not by alias, so it works whether the alias was rewritten to
  // `state` / `position` or kept as the device key.
  const positionBinding = equipment.dataBindings.find(
    (db) =>
      db.category === "shutter_position" ||
      db.category === ("position" as never) ||
      db.alias === "position",
  );
  const devicePosition =
    positionBinding && typeof positionBinding.value === "number" ? positionBinding.value : null;
  const position = slider.displayValue(devicePosition);

  // The move order: by category, then by alias, then by an enum that looks like OPEN / CLOSE.
  const moveBinding =
    equipment.orderBindings.find(
      (ob) => ob.category === "pool_cover_move" || ob.category === "shutter_move",
    ) ??
    equipment.orderBindings.find(
      (ob) => ob.alias === "state" || /shutter\d*_state/.test(ob.alias),
    ) ??
    equipment.orderBindings.find((ob) => {
      if (ob.type !== "enum" || !ob.enumValues) return false;
      const upper = ob.enumValues.map((v) => (typeof v === "string" ? v.toUpperCase() : ""));
      return upper.includes("OPEN") && upper.includes("CLOSE");
    });

  const handleCommand = async (command: "OPEN" | "STOP" | "CLOSE") => {
    if (executing || !moveBinding) return;
    setExecuting(true);
    try {
      const enumMatch = moveBinding.enumValues?.find((v) => v.toUpperCase() === command);
      await onExecuteOrder(moveBinding.alias, enumMatch ?? command);
    } finally {
      setExecuting(false);
    }
  };

  const hasState = !!moveBinding;
  // A bridge that cannot stop the cover mid-travel omits "STOP" from the move order's enum.
  const hasStop =
    !moveBinding?.enumValues || moveBinding.enumValues.some((v) => v.toUpperCase() === "STOP");

  return (
    <WidgetCard label={label} sublabel={sublabel}>
      <div className="grid grid-cols-[1fr_auto_1fr] items-center h-[104px] my-auto">
        <div />
        {/* Nudged up: the icon is centred in its viewBox and the slot reads it slightly low. */}
        <div className="-mt-3">
          {renderWidgetStateIcon(iconKey, <PoolCoverIcon position={position} />)}
        </div>
        <div className="pl-2">
          {position === null ? (
            <span className="text-lead text-text-tertiary">{"\u2013"}</span>
          ) : position === 100 ? (
            <span className="text-small font-medium text-text-secondary px-2 py-0.5 rounded-sm bg-border-light">
              {t("controls.opened")}
            </span>
          ) : position === 0 ? (
            <span className="text-small font-medium text-text-secondary px-2 py-0.5 rounded-sm bg-border-light">
              {t("controls.closed")}
            </span>
          ) : (
            <div className="flex items-baseline gap-0.5">
              <span className="text-lead font-semibold text-text tabular-nums leading-none">
                {position}
              </span>
              <span className="text-caption font-medium text-text-tertiary">%</span>
            </div>
          )}
        </div>
      </div>

      {hasState && equipment.enabled && (
        <div className="flex justify-center gap-3 mt-auto pt-1">
          <button
            onClick={() => handleCommand("OPEN")}
            disabled={executing}
            className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-primary/40 hover:text-primary hover:bg-primary/5 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
            title={t("controls.open")}
          >
            {executing ? (
              <Loader2 size={16} className="animate-spin" />
            ) : (
              <ChevronLeft size={16} strokeWidth={2} />
            )}
          </button>
          {hasStop && (
            <button
              onClick={() => handleCommand("STOP")}
              disabled={executing}
              className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-text-tertiary hover:text-text hover:bg-border-light active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
              title={t("controls.stop")}
            >
              <Square size={11} strokeWidth={2.5} />
            </button>
          )}
          <button
            onClick={() => handleCommand("CLOSE")}
            disabled={executing}
            className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-primary/40 hover:text-primary hover:bg-primary/5 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
            title={t("controls.close")}
          >
            <ChevronRight size={16} strokeWidth={2} />
          </button>
        </div>
      )}
    </WidgetCard>
  );
}

// ============================================================
// Thermostat equipment widget
// ============================================================

function ThermostatEquipmentWidget({
  label,
  sublabel,
  equipment,
  onExecuteOrder,
  iconKey,
}: {
  label: string;
  sublabel?: string;
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
  iconKey?: string;
}) {
  const { t } = useTranslation();
  const [executing, setExecuting] = useState<string | null>(null);
  // Spec 196, slice 8a: the setpoint stepper sends one order after the last
  // tap and holds the requested value; the thermometer follows what it shows.
  const setpoint = resolveSetpoint(equipment);
  const commitDelay = useSetpointCommitDelay(equipment);
  const [shownSetpoint, setShownSetpoint] = useState<number | null>(null);

  const insideTempBinding = equipment.dataBindings.find((b) => b.alias === "temperature");
  const isOn = thermostatPowerStateBinding(equipment.dataBindings)?.value === true;
  const insideTemp = typeof insideTempBinding?.value === "number" ? insideTempBinding.value : null;
  const displaySetpoint = shownSetpoint ?? setpoint.value;

  const hasPowerOrder = equipment.orderBindings.some((o) => o.alias === "power");
  const setpointOrder = setpoint.order;

  const thermometerLevel = setpointLevel(displaySetpoint, setpoint.min, setpoint.max);

  const exec = async (alias: string, value: unknown) => {
    if (executing) return;
    setExecuting(alias);
    try {
      await onExecuteOrder(alias, value);
    } finally {
      setExecuting(null);
    }
  };

  return (
    <WidgetCard label={label} sublabel={sublabel}>
      {/* Zone 2: Picto + temp + power */}
      <div className="grid grid-cols-[1fr_auto_1fr] items-center h-[104px] my-auto">
        <div />
        {renderWidgetStateIcon(iconKey, <ThermometerIcon warm={isOn} level={thermometerLevel} />)}
        <div className="flex flex-col items-start gap-2 pl-2">
          {insideTemp !== null ? (
            <div className="flex items-baseline gap-0.5">
              <span className="text-title font-semibold text-text tabular-nums leading-none">
                {formatTemperature(insideTemp, { style: "compact" })}
              </span>
            </div>
          ) : (
            <span className="text-title text-text-tertiary">{"\u2013"}</span>
          )}
          {hasPowerOrder && equipment.enabled && (
            <button
              onClick={() => exec("power", !isOn)}
              disabled={executing === "power"}
              className={`w-7 h-7 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed ${
                isOn
                  ? "!border-heat/40 !text-heat !bg-heat/5 hover:!bg-heat/10"
                  : "hover:border-primary/40 hover:text-primary hover:bg-primary/5"
              }`}
              title={isOn ? t("controls.turnOff") : t("controls.turnOn")}
            >
              {executing === "power" ? (
                <Loader2 size={14} className="animate-spin" />
              ) : (
                <Power size={14} strokeWidth={1.5} />
              )}
            </button>
          )}
        </div>
      </div>

      {/* Zone 3: Setpoint controls */}
      {setpointOrder && setpoint.value !== null && (
        <SetpointStepper
          size="md"
          valueStyle="compact"
          className="mt-auto pt-1"
          value={setpoint.value}
          min={setpoint.min}
          max={setpoint.max}
          step={setpoint.step}
          unit="°C"
          label={t("thermostat.target")}
          debounceMs={commitDelay}
          onCommit={(v) => onExecuteOrder(setpointOrder, v)}
          onShownChange={setShownSetpoint}
        />
      )}
    </WidgetCard>
  );
}

// ============================================================
// Sensor equipment widget
// ============================================================

function SensorEquipmentWidget({
  label,
  sublabel,
  equipment,
  iconKey,
  visibleBindings,
}: {
  label: string;
  sublabel?: string;
  equipment: EquipmentWithDetails;
  iconKey?: string;
  visibleBindings?: string[];
}) {
  const { sensorBindings, batteryBindings, batteryAlert } = useEquipmentState(equipment);

  const sensorIcon = renderWidgetStateIcon(iconKey, <MultiSensorIcon />);

  // Filter and order bindings according to visibleBindings config
  const filteredBindings =
    visibleBindings && visibleBindings.length > 0
      ? visibleBindings
          .map((alias) => sensorBindings.find((b) => b.alias === alias))
          .filter((b): b is (typeof sensorBindings)[number] => !!b)
      : sensorBindings;

  return (
    <WidgetCard label={label} sublabel={sublabel}>
      {/* Zone 2: Picto + Etat, centered vertically (no bottom controls).
       *
       * The readings, unlike the one short word the other tiles put in this
       * track, need a real width, and `overflow-y-auto` was quietly taking it
       * away: an item that scrolls has an automatic minimum size of zero, so
       * the track collapsed to its `1fr` share.
       *
       * `min-w-fit` gives the column its minimum back, and the picto may now
       * scale down to 72 px. The empty spacer therefore yields first, the
       * drawing slides left and shrinks next, and the readings are the last
       * thing on the tile to lose any ground. */}
      <div className="grid grid-cols-[1fr_auto_1fr] items-center flex-1 min-h-0">
        <div />
        <div className="min-w-[72px] [&>svg]:max-w-full [&>svg]:h-auto">{sensorIcon}</div>
        <div className="flex flex-col items-start pl-2 min-w-fit max-h-full overflow-y-auto overflow-x-hidden">
          <SensorValues
            sensorBindings={filteredBindings}
            batteryBindings={batteryBindings}
            batteryAlert={batteryAlert}
            layout="column"
          />
        </div>
      </div>
    </WidgetCard>
  );
}

// ============================================================
// Generic fallback widget
// ============================================================

function GenericEquipmentWidget({
  label,
  sublabel,
  equipment,
}: {
  label: string;
  sublabel?: string;
  equipment: EquipmentWithDetails;
}) {
  const { t } = useTranslation();
  const { stateBinding, isOn, relay } = useEquipmentState(equipment);
  const primaryBinding = equipment.dataBindings[0] ?? null;

  return (
    <WidgetCard label={label} sublabel={sublabel}>
      {equipment.dataBindings.length === 0 ? (
        <span className="text-caption text-text-tertiary text-center">{t("dashboard.noData")}</span>
      ) : (
        <div className="flex flex-col items-center py-2 gap-1">
          {primaryBinding && (
            <span className="text-body text-text-secondary tabular-nums">
              {formatValue(primaryBinding.value, primaryBinding.unit)}
            </span>
          )}
          {stateBinding && (
            <span
              className={`text-micro font-medium px-2 py-0.5 rounded-full ${isOn ? "bg-success/10 text-success" : "bg-border-light text-text-tertiary"}`}
            >
              {relay === null ? EMPTY : isOn ? t("common.on") : t("common.off")}
            </span>
          )}
        </div>
      )}
    </WidgetCard>
  );
}
