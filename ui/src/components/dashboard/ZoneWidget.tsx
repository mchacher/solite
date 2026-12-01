// Ported from Sowel ui/src/components/dashboard/ZoneWidget.tsx (commit e706a146), the classes and
// the layouts unchanged. Cuts (spec 075): the awning, water and pool families (the box serves
// four: Sowel's route refuses `awnings`, spec 091 keeps it out too), the heaters' mode menu and the "heater" type (a relay heater reads ON as eco, so the heating
// tile, which paints a zone warm on a relay that is on, leaves it out, spec 084), the shared family
// table and the descendant ids (now in widget-zone.ts). Kept: lights, shutters, heating
// (power on and off, the setpoint stepper) and sensors, through the zone orders the box serves.
import { useState, useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
  Loader2,
  Lightbulb,
  LightbulbOff,
  ChevronUp,
  Square,
  ChevronDown,
  Power,
} from "lucide-react";
import type { DashboardWidget, EquipmentWithDetails, ZoneWithChildren } from "../../types";
import { executeZoneOrder } from "../../api";
import { allSupportStop } from "../equipments/bindingUtils";
import { thermostatPowerStateBinding } from "../../lib/thermostat-state";
import { useSliderOverride } from "../../hooks/useSliderOverride";
import { useSetpointCommitDelay } from "../../hooks/useSetpointCommit";
import { SetpointStepper } from "../equipments/SetpointStepper";
import { setpointLevel, zoneSetpointBounds } from "../equipments/setpoint";
import { LightBulbIcon, ShutterWidgetIcon, ThermometerIcon, MultiSensorIcon } from "./WidgetIcons";
import { shutterLevel } from "./widget-icons";
import { WidgetCard } from "./WidgetCard";
import { formatTemperature } from "../../lib/format";
import { equipmentsOfZoneFamily } from "./widget-zone";

interface ZoneWidgetProps {
  widget: DashboardWidget;
  zone: ZoneWithChildren | null;
  /** Path-aware zone label (spec 139), preferred over the bare zone name. */
  zoneLabel?: string;
  equipments: EquipmentWithDetails[];
}

export function ZoneWidget({ widget, zone, zoneLabel, equipments }: ZoneWidgetProps) {
  const { t } = useTranslation();
  const [commandLoading, setCommandLoading] = useState<string | null>(null);

  const family = widget.family!;

  const filteredEquipments = useMemo(
    () => equipmentsOfZoneFamily(equipments, zone, family),
    [equipments, zone, family],
  );

  const zoneName = zoneLabel ?? zone?.name ?? t("dashboard.unknownZone");
  const label = widget.label || zoneName;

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

  if (family === "shutters") {
    return (
      <ZoneShutterWidget
        label={label}
        filteredEquipments={filteredEquipments}
        commandLoading={commandLoading}
        onCommand={handleZoneCommand}
      />
    );
  }

  if (family === "lights") {
    return (
      <ZoneLightsWidget
        label={label}
        filteredEquipments={filteredEquipments}
        commandLoading={commandLoading}
        onCommand={handleZoneCommand}
      />
    );
  }

  if (family === "heating") {
    return (
      <ZoneHeatingWidget
        label={label}
        filteredEquipments={filteredEquipments}
        commandLoading={commandLoading}
        onCommand={handleZoneCommand}
      />
    );
  }

  if (family === "sensors") {
    return <ZoneSensorsWidget label={label} filteredEquipments={filteredEquipments} />;
  }

  return null;
}

// ============================================================
// Shared zone widget card shell
// ============================================================

function ZoneWidgetCard({
  label,
  children,
  empty,
}: {
  label: string;
  children: React.ReactNode;
  empty?: boolean;
}) {
  const { t } = useTranslation();
  return (
    <WidgetCard label={label}>
      {empty ? (
        <span className="text-caption text-text-tertiary text-center">
          {t("dashboard.noEquipments")}
        </span>
      ) : (
        children
      )}
    </WidgetCard>
  );
}

// ============================================================
// Lights zone widget
// ============================================================

function ZoneLightsWidget({
  label,
  filteredEquipments,
  commandLoading,
  onCommand,
}: {
  label: string;
  filteredEquipments: EquipmentWithDetails[];
  commandLoading: string | null;
  onCommand: (orderKey: string, value?: unknown) => void;
}) {
  const { t } = useTranslation();
  const slider = useSliderOverride();

  const { onCount, allDimmable, avgBrightness } = useMemo(() => {
    let on = 0;
    let dimmableCount = 0;
    const brightnessValues: number[] = [];

    for (const eq of filteredEquipments) {
      const stateBinding = eq.dataBindings.find((b) => b.category === "light_state");
      if (stateBinding) {
        const val = stateBinding.value;
        if (val === true || val === "ON" || val === 1) on++;
      }
      if (eq.type === "light_dimmable" || eq.type === "light_color") {
        dimmableCount++;
        const brightnessBinding = eq.dataBindings.find((b) => b.category === "light_brightness");
        if (brightnessBinding && typeof brightnessBinding.value === "number") {
          brightnessValues.push(brightnessBinding.value);
        }
      }
    }

    const avg =
      brightnessValues.length > 0
        ? Math.round(brightnessValues.reduce((a, b) => a + b, 0) / brightnessValues.length)
        : null;

    return {
      onCount: on,
      allDimmable: filteredEquipments.length > 0 && dimmableCount === filteredEquipments.length,
      avgBrightness: avg,
    };
  }, [filteredEquipments]);

  const anyOn = onCount > 0;
  const displayBrightness = slider.displayValue(avgBrightness);
  const brightnessPct =
    displayBrightness !== null ? Math.round((displayBrightness / 254) * 100) : null;

  const handleBrightnessCommit = () =>
    slider.onCommit((v) => {
      onCommand("allLightsBrightness", v);
      return Promise.resolve();
    });

  return (
    <ZoneWidgetCard label={label} empty={filteredEquipments.length === 0}>
      {/* Zone 2: Picto + Etat horizontal */}
      <div className="grid grid-cols-[1fr_auto_1fr] items-center h-[104px] my-auto">
        <div />
        <LightBulbIcon on={anyOn} />
        <div className="flex items-center gap-2 pl-2">
          {allDimmable && displayBrightness !== null ? (
            <>
              <input
                type="range"
                min={0}
                max={254}
                value={displayBrightness}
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
            <span className="text-small font-medium text-text-secondary">
              {onCount}/{filteredEquipments.length}
            </span>
          )}
        </div>
      </div>

      {/* Zone 3: Bouton */}
      <div className="flex justify-center gap-3 mt-auto pt-1">
        <button
          onClick={() => onCommand("allLightsOn")}
          disabled={commandLoading !== null}
          className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-primary/40 hover:text-primary hover:bg-primary/5 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
          title={t("zones.commands.allLightsOn")}
        >
          {commandLoading === "allLightsOn" ? (
            <Loader2 size={16} className="animate-spin" />
          ) : (
            <Lightbulb size={16} strokeWidth={1.5} />
          )}
        </button>
        <button
          onClick={() => onCommand("allLightsOff")}
          disabled={commandLoading !== null}
          className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-text-tertiary hover:text-text hover:bg-border-light active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
          title={t("zones.commands.allLightsOff")}
        >
          {commandLoading === "allLightsOff" ? (
            <Loader2 size={16} className="animate-spin" />
          ) : (
            <LightbulbOff size={16} strokeWidth={1.5} />
          )}
        </button>
      </div>
    </ZoneWidgetCard>
  );
}

// ============================================================
// Shutter zone widget
// ============================================================

function ZoneShutterWidget({
  label,
  filteredEquipments,
  commandLoading,
  onCommand,
}: {
  label: string;
  filteredEquipments: EquipmentWithDetails[];
  commandLoading: string | null;
  onCommand: (orderKey: string, value?: unknown) => void;
}) {
  const { t } = useTranslation();

  const avgPosition = useMemo(() => {
    const positions: number[] = [];
    for (const eq of filteredEquipments) {
      const binding = eq.dataBindings.find((b) => b.category === "shutter_position");
      if (binding && typeof binding.value === "number") {
        positions.push(binding.value);
      }
    }
    if (positions.length === 0) return null;
    return Math.round(positions.reduce((a, b) => a + b, 0) / positions.length);
  }, [filteredEquipments]);

  const level = avgPosition !== null ? shutterLevel(avgPosition) : null;
  // Hide the bulk Stop button if any shutter in this zone/subtree can't
  // really stop mid-travel: see allSupportStop().
  const hasStop = useMemo(() => allSupportStop(filteredEquipments), [filteredEquipments]);

  return (
    <ZoneWidgetCard label={label} empty={filteredEquipments.length === 0}>
      {/* Zone 2: Picto + Etat horizontal */}
      <div className="grid grid-cols-[1fr_auto_1fr] items-center h-[104px] my-auto">
        <div />
        <ShutterWidgetIcon level={level} />
        <div className="pl-2">
          {avgPosition === null ? (
            <span className="text-lead text-text-tertiary">{"\u2013"}</span>
          ) : avgPosition === 100 ? (
            <span className="text-small font-medium text-text-secondary px-2 py-0.5 rounded-sm bg-border-light">
              {t("controls.opened")}
            </span>
          ) : avgPosition === 0 ? (
            <span className="text-small font-medium text-text-secondary px-2 py-0.5 rounded-sm bg-border-light">
              {t("controls.closed")}
            </span>
          ) : (
            <div className="flex items-baseline gap-0.5">
              <span className="text-lead font-semibold text-text tabular-nums leading-none">
                {avgPosition}
              </span>
              <span className="text-caption font-medium text-text-tertiary">%</span>
            </div>
          )}
        </div>
      </div>

      {/* Zone 3: Bouton */}
      <div className="flex justify-center gap-3 mt-auto pt-1">
        <button
          onClick={() => onCommand("allShuttersOpen")}
          disabled={commandLoading !== null}
          className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-primary/40 hover:text-primary hover:bg-primary/5 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
          title={t("zones.commands.allShuttersOpen")}
        >
          {commandLoading === "allShuttersOpen" ? (
            <Loader2 size={16} className="animate-spin" />
          ) : (
            <ChevronUp size={16} strokeWidth={2} />
          )}
        </button>
        {hasStop && (
          <button
            onClick={() => onCommand("allShuttersStop")}
            disabled={commandLoading !== null}
            className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-text-tertiary hover:text-text hover:bg-border-light active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
            title={t("zones.commands.allShuttersStop")}
          >
            {commandLoading === "allShuttersStop" ? (
              <Loader2 size={16} className="animate-spin" />
            ) : (
              <Square size={11} strokeWidth={2.5} />
            )}
          </button>
        )}
        <button
          onClick={() => onCommand("allShuttersClose")}
          disabled={commandLoading !== null}
          className="w-10 h-10 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary hover:border-primary/40 hover:text-primary hover:bg-primary/5 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed"
          title={t("zones.commands.allShuttersClose")}
        >
          {commandLoading === "allShuttersClose" ? (
            <Loader2 size={16} className="animate-spin" />
          ) : (
            <ChevronDown size={16} strokeWidth={2} />
          )}
        </button>
      </div>
    </ZoneWidgetCard>
  );
}

// ============================================================
// Heating zone widget: thermometer icon + avg temperature
// ============================================================

function ZoneHeatingWidget({
  label,
  filteredEquipments,
  commandLoading,
  onCommand,
}: {
  label: string;
  filteredEquipments: EquipmentWithDetails[];
  commandLoading: string | null;
  onCommand: (orderKey: string, value?: unknown) => void | Promise<void>;
}) {
  const { t } = useTranslation();
  // Spec 196, slice 8a: bounds from the zone's thermostats, one order after
  // the last tap; the thermometer follows the value the stepper shows.
  const bounds = zoneSetpointBounds(filteredEquipments);
  const commitDelay = useSetpointCommitDelay(filteredEquipments);
  const [shownSetpoint, setShownSetpoint] = useState<number | null>(null);

  const { avgTemp, avgSetpoint, anyOn } = useMemo(() => {
    const temps: number[] = [];
    const setpoints: number[] = [];
    let on = false;

    for (const eq of filteredEquipments) {
      const tempBinding = eq.dataBindings.find((b) => b.alias === "temperature");
      if (tempBinding && typeof tempBinding.value === "number") {
        temps.push(tempBinding.value);
      }
      const spBinding = eq.dataBindings.find((b) => b.alias === "setpoint");
      if (spBinding && typeof spBinding.value === "number") {
        setpoints.push(spBinding.value);
      }
      const power = thermostatPowerStateBinding(eq.dataBindings);
      if (power?.value === true) on = true;
      if (!power) {
        // A submetered thermostat without a state binding (spec 176): read the
        // state's VALUE, its existence would paint the zone warm forever.
        const state = eq.dataBindings.find(
          (b) => b.alias === "state" || b.category === "light_state",
        );
        if (state?.value === true || state?.value === "ON") on = true;
      }
    }

    const avg = (arr: number[]) =>
      arr.length > 0 ? arr.reduce((a, b) => a + b, 0) / arr.length : null;

    return { avgTemp: avg(temps), avgSetpoint: avg(setpoints), anyOn: on };
  }, [filteredEquipments]);

  const displaySetpoint = shownSetpoint ?? avgSetpoint;

  const thermometerLevel = setpointLevel(displaySetpoint, bounds.min, bounds.max);

  return (
    <ZoneWidgetCard label={label} empty={filteredEquipments.length === 0}>
      {/* Zone 2: Picto + temp + power */}
      <div className="grid grid-cols-[1fr_auto_1fr] items-center h-[104px] my-auto">
        <div />
        <ThermometerIcon warm={anyOn} level={thermometerLevel} />
        <div className="flex flex-col items-start gap-2 pl-2">
          {avgTemp !== null ? (
            <div className="flex items-baseline gap-0.5">
              <span className="text-title font-semibold text-text tabular-nums leading-none">
                {formatTemperature(avgTemp, { style: "compact" })}
              </span>
            </div>
          ) : (
            <span className="text-title text-text-tertiary">{"\u2013"}</span>
          )}
          <div className="flex items-center gap-1">
            <button
              onClick={() => onCommand(anyOn ? "allThermostatsPowerOff" : "allThermostatsPowerOn")}
              disabled={commandLoading !== null}
              className={`w-7 h-7 flex items-center justify-center rounded-sm transition-all duration-150 cursor-pointer border border-border bg-surface text-text-secondary active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed ${
                anyOn
                  ? "!border-heat/40 !text-heat !bg-heat/5 hover:!bg-heat/10"
                  : "hover:border-primary/40 hover:text-primary hover:bg-primary/5"
              }`}
              title={anyOn ? t("controls.turnOff") : t("controls.turnOn")}
            >
              {commandLoading === "allThermostatsPowerOn" ||
              commandLoading === "allThermostatsPowerOff" ? (
                <Loader2 size={14} className="animate-spin" />
              ) : (
                <Power size={14} strokeWidth={1.5} />
              )}
            </button>
          </div>
        </div>
      </div>

      {/* Zone 3: Setpoint controls */}
      {avgSetpoint !== null && (
        <SetpointStepper
          size="md"
          valueStyle="compact"
          className="mt-auto pt-1"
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
    </ZoneWidgetCard>
  );
}

// ============================================================
// Sensors zone widget: gauge icon + primary values
// ============================================================

function ZoneSensorsWidget({
  label,
  filteredEquipments,
}: {
  label: string;
  filteredEquipments: EquipmentWithDetails[];
}) {
  // Aggregate key sensor values: avg temperature, avg humidity
  const aggregates = useMemo(() => {
    const temps: number[] = [];
    const humidities: number[] = [];

    for (const eq of filteredEquipments) {
      for (const b of eq.dataBindings) {
        if (b.category === "temperature" && typeof b.value === "number") {
          temps.push(b.value);
        }
        if (b.category === "humidity" && typeof b.value === "number") {
          humidities.push(b.value);
        }
      }
    }

    const avg = (arr: number[]) =>
      arr.length > 0 ? arr.reduce((a, b) => a + b, 0) / arr.length : null;

    return {
      avgTemp: avg(temps),
      avgHumidity: avg(humidities),
    };
  }, [filteredEquipments]);

  return (
    <ZoneWidgetCard label={label} empty={filteredEquipments.length === 0}>
      {/* Zone 2: Picto + Etat horizontal */}
      <div className="grid grid-cols-[1fr_auto_1fr] items-center h-[104px] my-auto">
        <div />
        <MultiSensorIcon />
        <div className="flex flex-col items-start gap-1 pl-2">
          {aggregates.avgTemp !== null && (
            <div className="flex items-baseline gap-0.5">
              <span className="text-title font-semibold text-text tabular-nums leading-none">
                {formatTemperature(aggregates.avgTemp, { style: "compact" })}
              </span>
            </div>
          )}
          {aggregates.avgHumidity !== null && (
            <div className="flex items-baseline gap-0.5">
              <span className="text-body font-semibold text-text tabular-nums leading-none">
                {Math.round(aggregates.avgHumidity)}
              </span>
              <span className="text-caption font-medium text-text-tertiary">%</span>
            </div>
          )}
          {aggregates.avgTemp === null && aggregates.avgHumidity === null && (
            <span className="text-title text-text-tertiary">{"\u2013"}</span>
          )}
        </div>
      </div>
    </ZoneWidgetCard>
  );
}
