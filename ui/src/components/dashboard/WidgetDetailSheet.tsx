// Ported from Sowel ui/src/components/dashboard/WidgetDetailSheet.tsx (commit e706a146), the
// classes and the layouts unchanged. Cuts (spec 075): everything but the dimmable and colour light,
// the shutter, the thermostat and the sensor sheets, and the lights, shutters, heating and sensors
// zone sheets: the weather station, forecast, heater, gate, car and charger sheets (the
// heater, the water heater and the water valve are plain toggles on their tile, spec 084), the
// awning, door and pool cover branches, the heaters' mode buttons, and the awning, water and pool
// zone sheets. Spec 091 brings the awning, door and pool cover back into the shutter's sheet (their
// drawing, words and arrows; the gate is a direct tap on a phone, so it has no sheet; spec 094 adds the ventilation's sheet, its speed selector). Changes: the footer link to the equipment's page is a hash link (Solite has no
// router, D19). Part of the lazy chunk of the phone's sheets.
import { useState, useMemo, useCallback, createElement } from "react";
import { useTranslation } from "react-i18next";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  Lightbulb,
  LightbulbOff,
  Loader2,
  Power,
  Square,
} from "lucide-react";
import type { DashboardWidget, EquipmentWithDetails, ZoneWithChildren } from "../../types";
import { executeZoneOrder } from "../../api";
import { useEquipmentState } from "../equipments/useEquipmentState";
import { findOrderByCategory, allSupportStop, relayValue } from "../equipments/bindingUtils";
import { thermostatPowerStateBinding } from "../../lib/thermostat-state";
import { useSliderOverride } from "../../hooks/useSliderOverride";
import { useSetpointCommitDelay } from "../../hooks/useSetpointCommit";
import { SetpointStepper } from "../equipments/SetpointStepper";
import { resolveSetpoint, setpointLevel, zoneSetpointBounds } from "../equipments/setpoint";
import { SensorValues } from "../equipments/SensorValues";
import {
  LightBulbIcon,
  ShutterWidgetIcon,
  AwningWidgetIcon,
  GarageDoorIcon,
  PoolCoverIcon,
  ThermometerIcon,
  MultiSensorIcon,
} from "./WidgetIcons";
import { doorWordPill } from "../equipments/door-pill";
import { VmcControl } from "../equipments/VmcControl";
import { CUSTOM_ICON_REGISTRY, customIconProps, shutterLevel } from "./widget-icons";
import { BottomSheet } from "./BottomSheet";
import { CardModePills } from "./CardModePills";
import { EQUIPMENT_ZONE_SEPARATOR } from "../../lib/zone-path";
import { brightnessPercent, brightnessScale } from "../../lib/brightness";
import { countsAsLit, dimmerSends, lightIsOn, sendAll, switchSends } from "../../lib/light-modules";
import { formatNumber, formatPercent, formatTemperature, EMPTY } from "../../lib/format";
import { HashLink } from "../ui/HashLink";
import { hashForDetail } from "../layout/admin-nav-items";
import { equipmentsOfZoneFamily } from "./widget-zone";

// ============================================================
// Equipment detail sheets
// ============================================================

interface EquipmentDetailProps {
  widget: DashboardWidget;
  equipment: EquipmentWithDetails;
  /** Zone qualifier (spec 139), set only when a homonym shares the dashboard. */
  equipmentZone?: string;
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>;
  onClose: () => void;
}

export function EquipmentDetailSheet({
  widget,
  equipment,
  equipmentZone,
  onExecuteOrder,
  onClose,
}: EquipmentDetailProps) {
  const { isLight, isShutter, isShutterFamily, isPoolCover, isThermostat, isSensor, isOn } =
    useEquipmentState(equipment);
  // Solite's hook does not return the position (Sowel's does): read from the binding.
  const positionBinding = equipment.dataBindings.find((b) => b.category === "shutter_position");
  const shutterPosition = typeof positionBinding?.value === "number" ? positionBinding.value : null;
  // A full-width sheet header has room for the joined form, unlike the cards.
  const label =
    widget.label ||
    (equipmentZone
      ? `${equipment.name}${EQUIPMENT_ZONE_SEPARATOR}${equipmentZone}`
      : equipment.name);
  const execOrder = (alias: string, value: unknown) => onExecuteOrder(equipment.id, alias, value);
  // Spec 196 (pr9-dashboard): the sheet's way to the equipment page (history, settings).
  const pageLink = <EquipmentPageLink equipmentId={equipment.id} />;
  // Spec 201: the phone card only shows the mode; its sheet changes it.
  const modePills = <CardModePills equipmentId={equipment.id} placement="inline" interactive />;

  // Sheet header icon: the hand-picked drawing only, rendered from the
  // equipment's live state like the tile it was opened from. Reading
  // `previewProps` here froze the sheet on the picker's thumbnail.
  const customEntry = widget.icon ? CUSTOM_ICON_REGISTRY[widget.icon] : undefined;
  const customIcon = customEntry ? (
    <div className="scale-[0.35]">
      {createElement(
        customEntry.component,
        customIconProps(customEntry, {
          // "Is this thing doing something": each family reads it from the
          // state the hook already resolved.
          on:
            isShutter || isShutterFamily || isPoolCover
              ? shutterPosition !== null && shutterPosition > 0
              : isOn,
          position: shutterPosition ?? undefined,
          level: shutterPosition !== null ? shutterLevel(shutterPosition) : undefined,
        }),
      )}
    </div>
  ) : undefined;

  if (isLight && (equipment.type === "light_dimmable" || equipment.type === "light_color")) {
    return (
      <BottomSheet
        open
        onClose={onClose}
        title={label}
        footer={pageLink}
        icon={customIcon}
        aside={modePills}
      >
        <LightDetailContent equipment={equipment} onExecuteOrder={execOrder} />
      </BottomSheet>
    );
  }

  if (isShutterFamily || isPoolCover) {
    return (
      <BottomSheet
        open
        onClose={onClose}
        title={label}
        footer={pageLink}
        icon={customIcon}
        aside={modePills}
      >
        <ShutterDetailContent equipment={equipment} onExecuteOrder={execOrder} />
      </BottomSheet>
    );
  }

  if (isThermostat) {
    return (
      <BottomSheet
        open
        onClose={onClose}
        title={label}
        footer={pageLink}
        icon={customIcon}
        aside={modePills}
      >
        <ThermostatDetailContent equipment={equipment} onExecuteOrder={execOrder} />
      </BottomSheet>
    );
  }

  if (equipment.type === "vmc") {
    return (
      <BottomSheet
        open
        onClose={onClose}
        title={label}
        footer={pageLink}
        icon={customIcon}
        aside={modePills}
      >
        <div className="p-4">
          <VmcControl equipment={equipment} onExecuteOrder={execOrder} />
        </div>
      </BottomSheet>
    );
  }

  if (isSensor && equipment.type === "sensor") {
    return (
      <BottomSheet
        open
        onClose={onClose}
        title={label}
        footer={pageLink}
        icon={customIcon}
        aside={modePills}
      >
        <SensorDetailContent
          equipment={equipment}
          visibleBindings={widget.config?.visibleBindings}
        />
      </BottomSheet>
    );
  }

  return null;
}

// ============================================================
// Zone detail sheet
// ============================================================

interface ZoneDetailProps {
  widget: DashboardWidget;
  zone: ZoneWithChildren | null;
  /** Path-aware zone label (spec 139), preferred over the bare zone name. */
  zoneLabel?: string;
  equipments: EquipmentWithDetails[];
  onClose: () => void;
}

export function ZoneDetailSheet({ widget, zone, zoneLabel, equipments, onClose }: ZoneDetailProps) {
  const { t } = useTranslation();
  const label = widget.label || zoneLabel || (zone ? `${zone.name}` : "");
  const family = widget.family;

  const filteredEquipments = useMemo(
    () => equipmentsOfZoneFamily(equipments, zone, family),
    [equipments, zone, family],
  );

  const [commandLoading, setCommandLoading] = useState<string | null>(null);

  const handleZoneCommand = useCallback(
    async (orderKey: string, value?: unknown) => {
      if (!widget.zoneId) return;
      setCommandLoading(orderKey);
      try {
        await executeZoneOrder(widget.zoneId, orderKey, value);
      } catch (err) {
        // The setpoint stepper reverts and says "not applied" on a rejection;
        // the other commands stay silent, the live updates tell the outcome.
        if (orderKey === "allThermostatsSetpoint") throw err;
      } finally {
        setCommandLoading(null);
      }
    },
    [widget.zoneId],
  );

  return (
    <BottomSheet open onClose={onClose} title={label}>
      {family === "lights" && (
        <ZoneLightsDetail
          equipments={filteredEquipments}
          commandLoading={commandLoading}
          onCommand={handleZoneCommand}
        />
      )}
      {family === "shutters" && (
        <ZoneShuttersDetail
          equipments={filteredEquipments}
          commandLoading={commandLoading}
          onCommand={handleZoneCommand}
        />
      )}
      {family === "heating" && (
        <ZoneHeatingDetail
          equipments={filteredEquipments}
          commandLoading={commandLoading}
          onCommand={handleZoneCommand}
        />
      )}
      {family === "sensors" && <ZoneSensorsDetail equipments={filteredEquipments} />}
      {filteredEquipments.length === 0 && (
        <p className="text-small text-text-tertiary text-center py-4">
          {t("dashboard.noEquipments")}
        </p>
      )}
    </BottomSheet>
  );
}

// ============================================================
// Zone lights detail (mobile)
// ============================================================

function ZoneLightsDetail({
  equipments,
  commandLoading,
  onCommand,
}: {
  equipments: EquipmentWithDetails[];
  commandLoading: string | null;
  onCommand: (orderKey: string, value?: unknown) => void;
}) {
  const { t } = useTranslation();
  const slider = useSliderOverride();

  const { onCount, allDimmable, avgBrightness } = useMemo(() => {
    let on = 0;
    let dimmableCount = 0;
    const brightnessValues: number[] = [];
    for (const eq of equipments) {
      if (countsAsLit(eq)) on++;
      if (eq.type === "light_dimmable" || eq.type === "light_color") {
        dimmableCount++;
        const bb = eq.dataBindings.find((b) => b.category === "light_brightness");
        if (bb && typeof bb.value === "number") brightnessValues.push(bb.value);
      }
    }
    const avg =
      brightnessValues.length > 0
        ? Math.round(brightnessValues.reduce((a, b) => a + b, 0) / brightnessValues.length)
        : null;
    return {
      onCount: on,
      allDimmable: equipments.length > 0 && dimmableCount === equipments.length,
      avgBrightness: avg,
    };
  }, [equipments]);

  const anyOn = onCount > 0;
  const displayBrightness = slider.displayValue(avgBrightness);
  const brightnessPct =
    displayBrightness !== null ? Math.round((displayBrightness / 254) * 100) : null;

  const handleBrightnessCommit = () =>
    slider.onCommit((v) => {
      onCommand("allLightsBrightness", v);
      return Promise.resolve();
    });

  if (equipments.length === 0) return null;

  return (
    <div className="flex flex-col gap-6">
      <div className="flex justify-center">
        <LightBulbIcon on={anyOn} />
      </div>

      <div className="text-center text-small text-text-secondary">
        {onCount}/{equipments.length} {t("dashboard.family.lights").toLowerCase()}
      </div>

      {allDimmable && displayBrightness !== null && (
        <div className="flex items-center gap-3">
          <input
            type="range"
            min={0}
            max={254}
            value={displayBrightness}
            onPointerDown={slider.onStart}
            onChange={(e) => slider.onChange(Number(e.currentTarget.value))}
            onMouseUp={handleBrightnessCommit}
            onTouchEnd={handleBrightnessCommit}
            className="flex-1 h-12 slider-active"
          />
          <span className="text-title font-semibold text-text tabular-nums min-w-[40px] text-right">
            {formatPercent(brightnessPct)}
          </span>
        </div>
      )}

      <div className="flex gap-3">
        <button
          onClick={() => onCommand("allLightsOn")}
          disabled={commandLoading !== null}
          className="flex-1 h-12 flex items-center justify-center gap-2 rounded-sm border border-border bg-surface text-text-secondary hover:bg-border-light transition-colors cursor-pointer active:scale-[0.97]"
        >
          {commandLoading === "allLightsOn" ? (
            <Loader2 size={18} className="animate-spin" />
          ) : (
            <Lightbulb size={18} strokeWidth={1.5} />
          )}
          {t("zones.commands.allLightsOn")}
        </button>
        <button
          onClick={() => onCommand("allLightsOff")}
          disabled={commandLoading !== null}
          className="flex-1 h-12 flex items-center justify-center gap-2 rounded-sm border border-border bg-surface text-text-secondary hover:bg-border-light transition-colors cursor-pointer active:scale-[0.97]"
        >
          {commandLoading === "allLightsOff" ? (
            <Loader2 size={18} className="animate-spin" />
          ) : (
            <LightbulbOff size={18} strokeWidth={1.5} />
          )}
          {t("zones.commands.allLightsOff")}
        </button>
      </div>
    </div>
  );
}

// ============================================================
// Zone shutters detail (mobile)
// ============================================================

function ZoneShuttersDetail({
  equipments,
  commandLoading,
  onCommand,
}: {
  equipments: EquipmentWithDetails[];
  commandLoading: string | null;
  onCommand: (orderKey: string, value?: unknown) => void;
}) {
  const { t } = useTranslation();

  const avgPosition = useMemo(() => {
    const positions: number[] = [];
    for (const eq of equipments) {
      const binding = eq.dataBindings.find((b) => b.category === "shutter_position");
      if (binding && typeof binding.value === "number") positions.push(binding.value);
    }
    if (positions.length === 0) return null;
    return Math.round(positions.reduce((a, b) => a + b, 0) / positions.length);
  }, [equipments]);

  const level = avgPosition !== null ? shutterLevel(avgPosition) : null;
  const hasStop = useMemo(() => allSupportStop(equipments), [equipments]);

  if (equipments.length === 0) return null;

  return (
    <div className="flex flex-col gap-6">
      <div className="flex justify-center">
        <ShutterWidgetIcon level={level} />
      </div>

      <div className="text-center text-body font-medium text-text">
        {avgPosition === null
          ? "\u2013"
          : avgPosition === 100
            ? t("controls.opened")
            : avgPosition === 0
              ? t("controls.closed")
              : formatPercent(avgPosition)}
      </div>

      <div className="flex gap-3">
        <button
          onClick={() => onCommand("allShuttersOpen")}
          disabled={commandLoading !== null}
          className="flex-1 h-12 flex items-center justify-center rounded-sm border border-border bg-surface text-text-secondary hover:bg-border-light transition-colors cursor-pointer active:scale-[0.97]"
          title={t("zones.commands.allShuttersOpen")}
        >
          {commandLoading === "allShuttersOpen" ? (
            <Loader2 size={18} className="animate-spin" />
          ) : (
            <ChevronUp size={20} strokeWidth={2} />
          )}
        </button>
        {hasStop && (
          <button
            onClick={() => onCommand("allShuttersStop")}
            disabled={commandLoading !== null}
            className="flex-1 h-12 flex items-center justify-center rounded-sm border border-border bg-surface text-text-secondary hover:bg-border-light transition-colors cursor-pointer active:scale-[0.97]"
            title={t("zones.commands.allShuttersStop")}
          >
            {commandLoading === "allShuttersStop" ? (
              <Loader2 size={18} className="animate-spin" />
            ) : (
              <Square size={14} strokeWidth={2.5} />
            )}
          </button>
        )}
        <button
          onClick={() => onCommand("allShuttersClose")}
          disabled={commandLoading !== null}
          className="flex-1 h-12 flex items-center justify-center rounded-sm border border-border bg-surface text-text-secondary hover:bg-border-light transition-colors cursor-pointer active:scale-[0.97]"
          title={t("zones.commands.allShuttersClose")}
        >
          {commandLoading === "allShuttersClose" ? (
            <Loader2 size={18} className="animate-spin" />
          ) : (
            <ChevronDown size={20} strokeWidth={2} />
          )}
        </button>
      </div>
    </div>
  );
}

// ============================================================
// Zone heating detail (mobile)
// ============================================================

function ZoneHeatingDetail({
  equipments,
  commandLoading,
  onCommand,
}: {
  equipments: EquipmentWithDetails[];
  commandLoading: string | null;
  onCommand: (orderKey: string, value?: unknown) => void | Promise<void>;
}) {
  const { t } = useTranslation();
  // Spec 196, slice 8a: bounds from the zone's thermostats, one order after
  // the last tap, flushed if the sheet closes first.
  const bounds = zoneSetpointBounds(equipments);
  const commitDelay = useSetpointCommitDelay(equipments);
  const [shownSetpoint, setShownSetpoint] = useState<number | null>(null);

  const { avgTemp, avgSetpoint, anyOn } = useMemo(() => {
    const temps: number[] = [];
    const setpoints: number[] = [];
    let on = false;
    for (const eq of equipments) {
      const tempBinding = eq.dataBindings.find((b) => b.alias === "temperature");
      if (tempBinding && typeof tempBinding.value === "number") temps.push(tempBinding.value);
      const spBinding = eq.dataBindings.find((b) => b.alias === "setpoint");
      if (spBinding && typeof spBinding.value === "number") setpoints.push(spBinding.value);
      const power = thermostatPowerStateBinding(eq.dataBindings);
      if (power?.value === true) on = true;
    }
    const avg = (arr: number[]) =>
      arr.length > 0 ? arr.reduce((a, b) => a + b, 0) / arr.length : null;
    return { avgTemp: avg(temps), avgSetpoint: avg(setpoints), anyOn: on };
  }, [equipments]);

  const displaySetpoint = shownSetpoint ?? avgSetpoint;
  const thermometerLevel = setpointLevel(displaySetpoint, bounds.min, bounds.max);

  if (equipments.length === 0) return null;

  return (
    <div className="flex flex-col gap-6">
      <div className="flex items-center justify-center gap-6">
        <ThermometerIcon warm={anyOn} level={thermometerLevel} />
        <div className="flex flex-col items-center">
          {avgTemp !== null ? (
            <span className="text-value font-semibold text-text tabular-nums leading-none">
              {formatTemperature(avgTemp)}
            </span>
          ) : (
            <span className="text-value text-text-tertiary">{"\u2013"}</span>
          )}
        </div>
      </div>

      {avgSetpoint !== null && (
        <SetpointStepper
          size="lg"
          value={avgSetpoint}
          min={bounds.min}
          max={bounds.max}
          unit="°C"
          label={t("thermostat.target")}
          debounceMs={commitDelay}
          holdUntilReached
          onCommit={async (v) => {
            await onCommand("allThermostatsSetpoint", v);
          }}
          onShownChange={setShownSetpoint}
        />
      )}

      <button
        onClick={() => onCommand(anyOn ? "allThermostatsPowerOff" : "allThermostatsPowerOn")}
        disabled={commandLoading !== null}
        className={`h-12 flex items-center justify-center gap-2 rounded-sm text-body font-medium transition-all cursor-pointer ${
          anyOn
            ? "bg-heat/10 text-heat border border-heat/30 hover:bg-heat/20"
            : "bg-primary/10 text-primary border border-primary/30 hover:bg-primary/20"
        }`}
      >
        {commandLoading === "allThermostatsPowerOn" ||
        commandLoading === "allThermostatsPowerOff" ? (
          <Loader2 size={18} className="animate-spin" />
        ) : (
          <Power size={18} strokeWidth={1.5} />
        )}
        {anyOn ? t("controls.turnOff") : t("controls.turnOn")}
      </button>
    </div>
  );
}

// ============================================================
// Zone sensors detail (mobile)
// ============================================================

function ZoneSensorsDetail({ equipments }: { equipments: EquipmentWithDetails[] }) {
  const aggregates = useMemo(() => {
    const temps: number[] = [];
    const humidities: number[] = [];
    for (const eq of equipments) {
      for (const b of eq.dataBindings) {
        if (b.category === "temperature" && typeof b.value === "number") temps.push(b.value);
        if (b.category === "humidity" && typeof b.value === "number") humidities.push(b.value);
      }
    }
    const avg = (arr: number[]) =>
      arr.length > 0 ? arr.reduce((a, b) => a + b, 0) / arr.length : null;
    return { avgTemp: avg(temps), avgHumidity: avg(humidities) };
  }, [equipments]);

  if (equipments.length === 0) return null;

  return (
    <div className="flex flex-col gap-6">
      <div className="flex justify-center">
        <MultiSensorIcon />
      </div>
      <div className="flex flex-col items-center gap-2">
        {aggregates.avgTemp !== null && (
          <div className="flex items-baseline gap-1">
            <span className="text-display font-semibold text-text tabular-nums leading-none">
              {formatNumber(aggregates.avgTemp, { decimals: 1 })}
            </span>
            <span className="text-body font-medium text-text-tertiary">°C</span>
          </div>
        )}
        {aggregates.avgHumidity !== null && (
          <div className="flex items-baseline gap-1">
            <span className="text-title font-semibold text-text tabular-nums leading-none">
              {Math.round(aggregates.avgHumidity)}
            </span>
            <span className="text-body font-medium text-text-tertiary">%</span>
          </div>
        )}
        {aggregates.avgTemp === null && aggregates.avgHumidity === null && (
          <span className="text-title text-text-tertiary">{"\u2013"}</span>
        )}
      </div>
    </div>
  );
}

// ============================================================
// Light detail content (dimmable)
// ============================================================

function LightDetailContent({
  equipment,
  onExecuteOrder,
}: {
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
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

  // Category-first resolver, see spec 110.
  const toggleBinding =
    findOrderByCategory(equipment.orderBindings, ["light_toggle", "toggle_power"], ["state"]) ??
    equipment.orderBindings.find(
      (ob) => ob.type === "boolean" || (ob.alias === "state" && ob.type === "enum"),
    );
  const brightnessOrderBinding = findOrderByCategory(
    equipment.orderBindings,
    ["set_brightness"],
    ["brightness"],
  );
  // Issue #933: the dimmer's declared range; Zigbee's only when none is declared.
  const scale = brightnessScale(brightnessOrderBinding);
  const brightnessPct = brightness !== null ? brightnessPercent(brightness, scale) : null;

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

  const handleBrightnessCommit = () => {
    if (!brightnessOrderBinding) return;
    slider.onCommit((v) =>
      sendAll(
        dimmerSends(equipment, { alias: brightnessOrderBinding.alias, value: v }),
        onExecuteOrder,
      ),
    );
  };

  return (
    <div className="flex flex-col gap-6">
      {/* Icon centered */}
      <div className="flex justify-center">
        <LightBulbIcon on={isOn} />
      </div>

      {/* Brightness slider, full width horizontal */}
      {brightness !== null && (
        <div className="flex items-center gap-3">
          <input
            type="range"
            min={scale.min}
            max={scale.max}
            value={brightness}
            onPointerDown={slider.onStart}
            onChange={(e) => slider.onChange(Number(e.currentTarget.value))}
            onMouseUp={handleBrightnessCommit}
            onTouchEnd={handleBrightnessCommit}
            className="flex-1 h-12 slider-active"
          />
          <span className="text-title font-semibold text-text tabular-nums min-w-[40px] text-right">
            {formatPercent(brightnessPct)}
          </span>
        </div>
      )}

      {/* Toggle buttons */}
      {toggleBinding && equipment.enabled && (
        <div className="flex gap-3">
          <button
            onClick={handleToggle}
            disabled={executing}
            className={`flex-1 h-12 flex items-center justify-center gap-2 rounded-sm transition-all text-body font-medium cursor-pointer ${
              isOn
                ? "bg-active-bg text-active-ink border border-active"
                : "bg-border-light text-text-secondary border border-border hover:bg-border"
            }`}
          >
            {executing ? (
              <Loader2 size={18} className="animate-spin" />
            ) : (
              <Power size={18} strokeWidth={1.5} />
            )}
            {relay === null ? EMPTY : isOn ? t("controls.on") : t("controls.off")}
          </button>
        </div>
      )}
    </div>
  );
}

// ============================================================
// Shutter detail content
// ============================================================

function ShutterDetailContent({
  equipment,
  onExecuteOrder,
}: {
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
}) {
  const [executing, setExecuting] = useState(false);
  const slider = useSliderOverride();
  const { t } = useTranslation();

  const positionBinding = equipment.dataBindings.find((db) => db.category === "shutter_position");
  const devicePosition =
    positionBinding && typeof positionBinding.value === "number" ? positionBinding.value : null;
  const position = slider.displayValue(devicePosition);
  const level = position !== null ? shutterLevel(position) : null;
  const isAwning = equipment.type === "awning";
  const isDoor = equipment.type === "door";
  const isPoolCover = equipment.type === "pool_cover";
  const doorPill = doorWordPill(equipment);
  const OpenIcon = isPoolCover ? ChevronLeft : ChevronUp;
  const CloseIcon = isPoolCover ? ChevronRight : ChevronDown;
  const openLabel = isAwning ? t("controls.retract") : t("controls.open");
  const closeLabel = isAwning ? t("controls.extend") : t("controls.close");
  const atHundred = isAwning
    ? t("controls.deployed")
    : isDoor
      ? t("controls.doorOpen")
      : t("controls.opened");
  const atZero = isAwning
    ? t("controls.retracted")
    : isDoor
      ? t("controls.doorClosed")
      : t("controls.closed");

  // Resolve the move + position-set bindings by category first, falling back
  // to the conventional alias (`state`, `position`) and finally to any
  // shutter-flavoured key. Matches EquipmentWidget's resolver so manually
  // rebound shutters (alias defaulting to the device key) keep working here.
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
  const hasPosition = !!positionOrderBinding;
  // Some bridges cannot actually stop the shutter mid-travel. The integration
  // signals this by omitting "STOP" from the move order's enumValues.
  const hasStop =
    !moveBinding?.enumValues || moveBinding.enumValues.some((v) => v.toUpperCase() === "STOP");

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

  const handlePositionCommit = () => {
    if (!positionOrderBinding) return;
    slider.onCommit((v) => onExecuteOrder(positionOrderBinding.alias, v));
  };

  return (
    <div className="flex flex-col gap-6">
      {/* Icon centered */}
      <div className="flex justify-center">
        {isAwning ? (
          <AwningWidgetIcon deployed={position !== null && position > 0} />
        ) : isDoor ? (
          <GarageDoorIcon
            open={doorPill ? doorPill.key === "controls.doorOpen" : (position ?? 0) > 0}
          />
        ) : isPoolCover ? (
          <PoolCoverIcon position={position} />
        ) : (
          <ShutterWidgetIcon level={level} />
        )}
      </div>
      {doorPill && (
        <div className="flex justify-center">
          <span className={`text-small font-medium px-2 py-0.5 rounded-sm ${doorPill.className}`}>
            {t(doorPill.key)}
          </span>
        </div>
      )}

      {/* Position slider, full width horizontal */}
      {position !== null && hasPosition && (
        <div className="flex items-center gap-3">
          <input
            type="range"
            min={0}
            max={100}
            value={position}
            onPointerDown={slider.onStart}
            onChange={(e) => slider.onChange(Number(e.currentTarget.value))}
            onMouseUp={handlePositionCommit}
            onTouchEnd={handlePositionCommit}
            className="flex-1 h-12"
          />
          <span className="text-title font-semibold text-text tabular-nums min-w-[40px] text-right">
            {position === 100 ? atHundred : position === 0 ? atZero : formatPercent(position)}
          </span>
        </div>
      )}

      {/* Action buttons, full width. */}
      {hasState && equipment.enabled && (
        <div className="flex gap-3">
          <button
            onClick={() => handleCommand("OPEN")}
            disabled={executing}
            title={openLabel}
            aria-label={openLabel}
            className="flex-1 h-12 flex items-center justify-center rounded-sm border border-border bg-surface text-text-secondary hover:bg-border-light transition-colors cursor-pointer active:scale-[0.97]"
          >
            <OpenIcon size={20} strokeWidth={2} />
          </button>
          {hasStop && (
            <button
              onClick={() => handleCommand("STOP")}
              disabled={executing}
              className="flex-1 h-12 flex items-center justify-center rounded-sm border border-border bg-surface text-text-secondary hover:bg-border-light transition-colors cursor-pointer active:scale-[0.97]"
            >
              <Square size={14} strokeWidth={2.5} />
            </button>
          )}
          <button
            onClick={() => handleCommand("CLOSE")}
            disabled={executing}
            title={closeLabel}
            aria-label={closeLabel}
            className="flex-1 h-12 flex items-center justify-center rounded-sm border border-border bg-surface text-text-secondary hover:bg-border-light transition-colors cursor-pointer active:scale-[0.97]"
          >
            <CloseIcon size={20} strokeWidth={2} />
          </button>
        </div>
      )}
    </div>
  );
}

// ============================================================
// Thermostat detail content
// ============================================================

function ThermostatDetailContent({
  equipment,
  onExecuteOrder,
}: {
  equipment: EquipmentWithDetails;
  onExecuteOrder: (alias: string, value: unknown) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [executing, setExecuting] = useState<string | null>(null);
  // Spec 196, slice 8a: one order after the last tap, flushed if the sheet
  // closes first; the thermometer follows the value the stepper shows.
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
    <div className="flex flex-col gap-6">
      {/* Thermometer + current temp */}
      <div className="flex items-center justify-center gap-6">
        <ThermometerIcon warm={isOn} level={thermometerLevel} />
        <div className="flex flex-col items-center">
          {insideTemp !== null ? (
            <span className="text-value font-semibold text-text tabular-nums leading-none">
              {formatTemperature(insideTemp)}
            </span>
          ) : (
            <span className="text-value text-text-tertiary">{"\u2013"}</span>
          )}
        </div>
      </div>

      {/* Setpoint controls, large */}
      {setpointOrder && setpoint.value !== null && (
        <SetpointStepper
          size="lg"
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

      {/* Power toggle */}
      {hasPowerOrder && equipment.enabled && (
        <button
          onClick={() => exec("power", !isOn)}
          disabled={executing === "power"}
          className={`h-12 flex items-center justify-center gap-2 rounded-sm text-body font-medium transition-all cursor-pointer ${
            isOn
              ? "bg-heat/10 text-heat border border-heat/30 hover:bg-heat/20"
              : "bg-primary/10 text-primary border border-primary/30 hover:bg-primary/20"
          }`}
        >
          {executing === "power" ? (
            <Loader2 size={18} className="animate-spin" />
          ) : (
            <Power size={18} strokeWidth={1.5} />
          )}
          {isOn ? t("controls.turnOff") : t("controls.turnOn")}
        </button>
      )}
    </div>
  );
}

// ============================================================
// Sensor detail content
// ============================================================

function SensorDetailContent({
  equipment,
  visibleBindings,
}: {
  equipment: EquipmentWithDetails;
  visibleBindings?: string[];
}) {
  const { sensorBindings, batteryBindings } = useEquipmentState(equipment);

  const filteredBindings =
    visibleBindings && visibleBindings.length > 0
      ? visibleBindings
          .map((alias) => sensorBindings.find((b) => b.alias === alias))
          .filter((b): b is (typeof sensorBindings)[number] => !!b)
      : sensorBindings;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex justify-center">
        <MultiSensorIcon />
      </div>
      <SensorValues
        sensorBindings={filteredBindings}
        batteryBindings={batteryBindings}
        layout="column"
      />
    </div>
  );
}

/** "Voir la fiche" at the foot of an equipment sheet (spec 196, pr9-dashboard). */
function EquipmentPageLink({ equipmentId }: { equipmentId: string }) {
  const { t } = useTranslation();
  return (
    <HashLink
      href={hashForDetail("equipments", equipmentId, "dashboard")}
      className="flex items-center justify-center min-h-[44px] text-small font-medium text-primary hover:text-primary-hover"
    >
      {t("equipments.openPage")} ›
    </HashLink>
  );
}
