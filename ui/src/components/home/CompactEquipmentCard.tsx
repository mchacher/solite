// Ported from Sowel ui/src/components/home/CompactEquipmentCard.tsx (Sowel commit 5da84dc1, UI
// 1.87.0), cut to the twenty-one types of the box (specs 069, 084, 091 and 094, decision D96): lights,
// switch, sensor, shutter, thermostat, button, water heater, heater, water valve, the three energy
// meters, the appliance, the awning, the door, the gate, the pool pump, the pool cover, the
// ventilation (spec 094: its speed selector) and the generic row. Spec 091: the gate's row has its state pill and one button (no confirmation, no
// multi-action buttons). Spec 091: a meter's row shows its live power (never an
// energy), the appliance's its state; the appliance's progress and remaining time are cut. Cut:
// the other types' readings and controls, the camera, the weather summaries, the timed command, the
// solar channel, Sowel's router state, the water heater's day energy (the box keeps no day
// computation), the water valve's flow and irrigation settings (a plain toggle, `LightControl`) and
// the heater's pilot-wire mode menu.
// Changes: the row's link is a hash link; the thermostat's row has no power button (its own on/off
// is switched from its dashboard tile and the room's heating); the text of a refused order stays under the row for five seconds
// (`role="alert"`, spec 030): the box answers with a reason Sowel's engine has not.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ApiError } from "../../api/client";
import { apiErrorText } from "../../lib/api-error";
import type { EquipmentWithDetails } from "../../types";
import { useEquipmentState, formatValue } from "../equipments/useEquipmentState";
import { SensorValues } from "../equipments/SensorValues";
import { LightControl } from "../equipments/LightControl";
import { findMainOnOffOrder } from "../equipments/bindingUtils";
import { HeaterControl, HeaterModeBadge } from "../equipments/HeaterControl";
import { ShutterControl, ShutterStatePill } from "../equipments/ShutterControl";
import { GateControl, GateStateBadge } from "../equipments/GateControl";
import { VmcControl } from "../equipments/VmcControl";
import { ThermostatCard, ThermostatInsideTemp } from "../equipments/ThermostatCard";
import { EquipmentStatusBadge } from "../equipments/EquipmentStatusBadge";
import { familyOf, tileClasses } from "../../lib/equipment-family";
import { hasRowStateIcon, rowStateOf } from "./row-state-icon";
import { EquipmentRow, RowControls, RowName, RowReadings, RowSpacer } from "./equipment-row-layout";
import { resolvePowerReading } from "../../lib/power-reading";
import { formatRelative } from "../../lib/format-relative";
import { formatPower, formatTemperature } from "../../lib/format";
import { hashForDetail } from "../layout/admin-nav-items";
import { EMPTY } from "../../lib/format";
import { pickLivePowerBinding } from "../../lib/energy-meter-display";
import { applianceIsOn, applianceState, applianceStateLabelKey } from "../../lib/appliance";

/** How long the text of a refused order stays under the equipment, in milliseconds. */
export const ORDER_ERROR_MS = 5000;

interface CompactEquipmentCardProps {
  equipment: EquipmentWithDetails;
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>;
}

export function CompactEquipmentCard({ equipment, onExecuteOrder }: CompactEquipmentCardProps) {
  const { t } = useTranslation();
  const [error, setError] = useState<string | null>(null);
  const clear = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(
    () => () => {
      if (clear.current) clearTimeout(clear.current);
    },
    [],
  );

  const {
    isLight,
    isSwitch,
    isWaterHeater,
    isWaterValve,
    isHeater,
    isEnergyMeter,
    isAppliance,
    isShutterFamily,
    isGate,
    isPoolPump,
    isPoolCover,
    isSensor,
    isThermostat,
    stateBinding,
    isOn,
    relay,
    sensorBindings,
    batteryBindings,
    iconElement,
    running,
  } = useEquipmentState(equipment);
  // The shutter, the awning, the door and the pool cover share the shutter's row control.
  const isShutter = isShutterFamily || isPoolCover;
  const isVmc = equipment.type === "vmc";
  const isKnownType =
    isVmc ||
    isLight ||
    isSwitch ||
    isWaterHeater ||
    isWaterValve ||
    isHeater ||
    isEnergyMeter ||
    isAppliance ||
    isSensor ||
    isShutter ||
    isGate ||
    isThermostat;
  // The equipments the row draws with the on/off control of a light (the pool pump is a relay).
  const isRelay = isLight || isSwitch || isWaterHeater || isWaterValve || isPoolPump;
  const primaryBinding = !isKnownType ? (equipment.dataBindings[0] ?? null) : null;

  // A switch that meters its power shows it live next to the toggle; a bare relay has no power
  // binding, so no reading.
  const powerReading = resolvePowerReading(
    equipment,
    equipment.dataBindings.find((b) => b.category === "power"),
  );
  // A water heater on a metered relay shows it the same way (spec 084).
  const switchPowerW = isSwitch || isWaterHeater ? powerReading.watts : null;
  const switchPowerStale =
    (isSwitch || isWaterHeater) && powerReading.verdict === "stale" ? powerReading.since : null;
  // Water heater: the water temperature next to the toggle (aliased water_temperature).
  const waterHeaterTempC = isWaterHeater
    ? (() => {
        const p = equipment.dataBindings.find((b) => b.alias === "water_temperature");
        return typeof p?.value === "number" ? p.value : null;
      })()
    : null;

  const family = familyOf(equipment);
  const iconTile = tileClasses(family, running);
  const iconAnimation = isLight && running ? "animate-glow" : "";
  const href = hashForDetail("equipments", equipment.id);

  // A refused order, for 5 seconds: the server's own text for a 502 or a 503, the translated text
  // of Sowel's helper when no answer came (a network error). Every control of the row goes
  // through it; `execFor` never throws, so a control never sees a rejection.
  const execFor = async (alias: string, value: unknown): Promise<void> => {
    try {
      await onExecuteOrder(equipment.id, alias, value);
    } catch (err) {
      showRefusal(err);
    }
  };
  // The setpoint stepper must see the rejection to put the device's value back (Sowel's
  // `useSetpointCommit`), so the thermostat's orders show the text and rethrow.
  const execRethrow = async (alias: string, value: unknown): Promise<void> => {
    try {
      await onExecuteOrder(equipment.id, alias, value);
    } catch (err) {
      showRefusal(err);
      throw err;
    }
  };
  function showRefusal(err: unknown) {
    setError(
      err instanceof ApiError && err.status !== 0 && err.message ? err.message : apiErrorText(err),
    );
    if (clear.current) clearTimeout(clear.current);
    clear.current = setTimeout(() => setError(null), ORDER_ERROR_MS);
  }
  const refused = error && (
    <p role="alert" className="px-[1.1rem] pb-2 text-caption text-error">
      {error}
    </p>
  );

  // Spec 116: when the equipment is fully offline, render a minimal row (icon muted, name, badge)
  // instead of stale controls and values.
  if (equipment.status === "offline") {
    return (
      <div>
        <EquipmentRow>
          <div
            className={`w-8 h-8 rounded-md flex items-center justify-center flex-shrink-0 opacity-55 ${tileClasses(family, false)}`}
          >
            {iconElement}
          </div>
          <RowName href={href} name={equipment.name} />
          <RowSpacer />
          {/* Above the stretched link, so its tooltip (spec 116) can be hovered */}
          <span className="relative flex flex-shrink-0 ml-2">
            <EquipmentStatusBadge status="offline" reason={equipment.statusReason} size="sm" />
          </span>
        </EquipmentRow>
        {refused}
      </div>
    );
  }

  // #1163: every piece right of the name is a reading or a control. Readings give way first
  // (`RowReadings`), and a row without a live control keeps its first one; controls never go
  // (`RowControls`): the name wraps.
  const rowState = hasRowStateIcon(equipment) ? rowStateOf(equipment, t) : null;
  // A disabled equipment shows its icon and name only, as Sowel: no reading, no state pill, no
  // control.
  const controls = equipment.enabled;

  return (
    <div>
      <EquipmentRow>
        {/* Icon: a shutter draws its position in it, named for screen readers (#1163): on a
            phone it is the only place that state shows. */}
        <div
          className={`w-8 h-8 rounded-md flex items-center justify-center flex-shrink-0 ${iconTile} ${iconAnimation}`}
          data-row-state={rowState ? rowState.label : undefined}
          role={rowState ? "img" : undefined}
          aria-label={rowState?.label}
        >
          {rowState?.icon ?? iconElement}
        </div>

        {/* Name (and the degraded badge inline, spec 116): the row's one link */}
        <RowName
          href={href}
          name={equipment.name}
          badge={
            equipment.status === "degraded" && (
              <EquipmentStatusBadge
                status="degraded"
                reason={equipment.statusReason}
                size="sm"
                iconOnly
              />
            )
          }
        />
        <RowSpacer />

        {/* Energy meter (spec 091): the live power, or a dash and the age of a stale reading. */}
        {isEnergyMeter && controls && <CompactEnergyValues equipment={equipment} />}

        {/* Appliance (spec 091): its state, and its power. */}
        {isAppliance && controls && <CompactAppliance equipment={equipment} />}

        {/* Sensor values: the first value (and a battery alert) stay, the others give way. */}
        {isSensor && (sensorBindings.length > 0 || batteryBindings.length > 0) && (
          <RowReadings>
            <SensorValues
              sensorBindings={sensorBindings.slice(0, 1)}
              batteryBindings={batteryBindings}
            />
            {sensorBindings.slice(1).map((b) => (
              <SensorValues key={b.id} sensorBindings={[b]} batteryBindings={[]} />
            ))}
          </RowReadings>
        )}

        {/* The first value and the boolean state of any other equipment (a button) */}
        {!isKnownType && (
          <RowReadings gap="3">
            {primaryBinding && (
              <span className="text-small text-text-secondary tabular-nums">
                {formatValue(primaryBinding.value, primaryBinding.unit)}
              </span>
            )}
            {stateBinding && (
              <span
                className={`
                  text-micro font-medium px-2 py-0.5 rounded-full
                  ${isOn ? "bg-success/10 text-success" : "bg-border-light text-text-tertiary"}
                `}
              >
                {relay === null ? EMPTY : isOn ? t("common.on") : t("common.off")}
              </span>
            )}
          </RowReadings>
        )}

        {/* A light with no state order (read only) shows its state as the reading. */}
        {isRelay && controls && (
          <RowReadings>
            {waterHeaterTempC !== null && (
              <span className="text-small font-semibold text-text-secondary tabular-nums">
                {formatTemperature(waterHeaterTempC, { style: "compact" })}
              </span>
            )}
            {(isSwitch || isWaterHeater) && switchPowerW !== null && (
              <span className="text-small font-semibold text-text tabular-nums">
                {formatPower(switchPowerW)}
              </span>
            )}
            {/* The age beside the mark says the number is gone on purpose (#839). */}
            {(isSwitch || isWaterHeater) && switchPowerStale && (
              <span className="flex items-baseline gap-1">
                <span className="text-micro text-text-tertiary">
                  {formatRelative(switchPowerStale, t)}
                </span>
              </span>
            )}
            {/* With a toggle, the reading shows only to say the state is unknown. */}
            {(relay === null || !findMainOnOffOrder(equipment.orderBindings)) && stateBinding && (
              <span
                className={`text-micro font-medium px-2 py-0.5 rounded-full ${isOn ? "bg-success/10 text-success" : "bg-border-light text-text-tertiary"}`}
              >
                {relay === null ? EMPTY : isOn ? t("common.on") : t("common.off")}
              </span>
            )}
          </RowReadings>
        )}
        {isRelay && controls && !!findMainOnOffOrder(equipment.orderBindings) && (
          <RowControls>
            <LightControl equipment={equipment} onExecuteOrder={execFor} compact />
          </RowControls>
        )}

        {/* Heater: the Confort / Éco pill gives way; the toggle shows it too */}
        {isHeater && controls && (
          <RowReadings>
            <HeaterModeBadge equipment={equipment} />
          </RowReadings>
        )}
        {isHeater && controls && (
          <RowControls>
            <HeaterControl
              equipment={equipment}
              onExecuteOrder={execFor}
              compact
              withReadings={false}
            />
          </RowControls>
        )}

        {/* Ventilation (spec 094): the speed selector, off / V1 / V2. */}
        {isVmc && controls && (
          <RowControls>
            <VmcControl equipment={equipment} onExecuteOrder={execFor} compact />
          </RowControls>
        )}

        {/* Gate: the state pill gives way, the command stays. */}
        {isGate && controls && (
          <RowReadings fromSm={!rowState?.keepPill}>
            <GateStateBadge equipment={equipment} />
          </RowReadings>
        )}
        {isGate && controls && (
          <RowControls>
            <GateControl
              equipment={equipment}
              onExecuteOrder={execFor}
              compact
              withReadings={false}
            />
          </RowControls>
        )}

        {/* Shutter (and awning, door, pool cover): the state pill gives way, the buttons (and the slider, from sm) stay. */}
        {isShutter && controls && (
          <RowReadings fromSm={!rowState?.keepPill}>
            <ShutterStatePill equipment={equipment} />
          </RowReadings>
        )}
        {isShutter && controls && (
          <RowControls>
            <ShutterControl equipment={equipment} onExecuteOrder={execFor} withReadings={false} />
          </RowControls>
        )}

        {/* Thermostat: the room temperature gives way, the setpoint stays (no power button). */}
        {isThermostat && controls && (
          <RowReadings>
            <ThermostatInsideTemp equipment={equipment} />
          </RowReadings>
        )}
        {isThermostat && controls && (
          <RowControls>
            <ThermostatCard
              equipment={equipment}
              onExecuteOrder={execRethrow}
              withReadings={false}
            />
          </RowControls>
        )}
      </EquipmentRow>
      {refused}
    </div>
  );
}

/** An energy meter's row (spec 091): the live power, never an energy; the production one in green. */
function CompactEnergyValues({ equipment }: { equipment: EquipmentWithDetails }) {
  const { t } = useTranslation();
  const binding = pickLivePowerBinding(equipment.dataBindings);
  const reading = resolvePowerReading(equipment, binding);
  const flagged = reading.verdict === "current" && binding?.stale === true;
  const watts = flagged ? null : reading.watts;
  const since = flagged ? (binding?.lastUpdated ?? null) : reading.since;
  const color = equipment.type === "energy_production_meter" ? "text-success" : "text-text";
  return (
    <RowReadings gap="3">
      <span className={`text-small font-semibold ${color} tabular-nums`}>
        {watts !== null ? formatPower(watts) : EMPTY}
      </span>
      {(reading.verdict === "stale" || flagged) && (
        <span className="text-micro text-text-tertiary">{formatRelative(since, t)}</span>
      )}
    </RowReadings>
  );
}

/** An appliance's row (spec 091): off, or its state word (on without one) and its power. */
function CompactAppliance({ equipment }: { equipment: EquipmentWithDetails }) {
  const { t } = useTranslation();
  const isOn = applianceIsOn(equipment.dataBindings);
  const state = applianceState(equipment.dataBindings);
  const labelKey = state ? applianceStateLabelKey(state) : null;
  const power = resolvePowerReading(
    equipment,
    equipment.dataBindings.find((b) => b.alias === "power"),
  );
  if (!isOn || state === "off") {
    return (
      <RowReadings>
        <span className="text-micro text-text-tertiary">{t("controls.off")}</span>
      </RowReadings>
    );
  }
  const running = state === "running";
  return (
    <RowReadings gap="3">
      <span
        className={`text-micro font-medium px-1.5 py-0.5 rounded-full ${
          running ? "bg-active-bg text-active-ink" : "bg-border-light text-text-tertiary"
        }`}
      >
        {state ? (labelKey ? t(labelKey) : state) : t("controls.on")}
      </span>
      {power.watts !== null && (
        <span className="text-small text-text-secondary tabular-nums">
          {formatPower(power.watts)}
        </span>
      )}
    </RowReadings>
  );
}
