// Subset of Sowel ui/src/components/equipments/useEquipmentState.ts (Sowel commit 5da84dc1, UI
// 1.87.0): `computeElapsed`, `formatElapsed` and `formatValue`, copied unchanged, and the hook,
// cut (specs 069, 084 and 091) to the twenty-one types of the box (light, switch, shutter, sensor,
// button, thermostat, water heater, heater, water valve, the three energy meters, appliance,
// awning, door, gate, pool pump, pool cover). Cuts: the other types' flags, and the low-battery alerts
// store (the box keeps no alert feed: a sensor's battery shows from its own battery binding).
import type { ReactNode } from "react";
import type { BatteryAlert, DataBindingWithValue, EquipmentWithDetails } from "../../types";
import { TYPE_ICONS } from "./equipment-type-meta";
import { ShutterIcon } from "../icons/ShutterIcons";
import { getSensorIcon, getSensorBindings, getAllBatteryBindings } from "./sensorUtils";
import { formatDataValue, formatDuration } from "../../lib/format";
import { relayValue } from "./bindingUtils";
import { lightIsOn } from "../../lib/light-modules";
import { isRunning } from "./equipment-running";
import { familyOf, tileClasses } from "../../lib/equipment-family";
import { AwningIcon } from "../icons/AwningIcon";
import { doorState, isDoorOpenForCount, type DoorState } from "../../lib/door-state";
import { createElement } from "react";
import { DoorClosed, DoorOpen } from "lucide-react";
import { gateStateOf } from "../dashboard/gate-state";

export function useEquipmentState(equipment: EquipmentWithDetails) {
  const isLight =
    equipment.type === "light_onoff" ||
    equipment.type === "light_dimmable" ||
    equipment.type === "light_color";
  const isShutter = equipment.type === "shutter";
  // Spec 091: the awning and the door share the shutter's tile, control and row (Sowel's
  // `isShutterFamily`); the pool cover has a tile of its own; the gate and the pool pump are
  // flags of their own.
  const isAwning = equipment.type === "awning";
  const isDoor = equipment.type === "door";
  const isShutterFamily = isShutter || isAwning || isDoor;
  const isGate = equipment.type === "gate";
  const isPoolPump = equipment.type === "pool_pump";
  const isPoolCover = equipment.type === "pool_cover";
  // A button is shown by its readings too (its last action), as Sowel.
  const isSensor = equipment.type === "sensor" || equipment.type === "button";
  const isThermostat = equipment.type === "thermostat";
  // A switch (smart plug) is an ON/OFF relay: the control surface of a light, kept as its own
  // flag so it is not styled with the light glow.
  const isSwitch = equipment.type === "switch";
  // A water heater and a water valve are ON/OFF relays too, a heater a relay read as eco/comfort
  // (spec 084): Sowel's flags of the same names.
  const isWaterHeater = equipment.type === "water_heater";
  const isWaterValve = equipment.type === "water_valve";
  const isHeater = equipment.type === "heater";
  // Spec 091: the three energy meters and the appliance, read only.
  const isEnergyMeter =
    equipment.type === "energy_meter" ||
    equipment.type === "main_energy_meter" ||
    equipment.type === "energy_production_meter";
  const isAppliance = equipment.type === "appliance";

  // `light_state` is the canonical ON/OFF data category of every relay-style equipment.
  const stateBinding: DataBindingWithValue | null =
    equipment.dataBindings.find((b) => b.category === "light_state" || b.alias === "state") ?? null;
  // A light on several modules is on when one of them is (spec 122).
  const relay = lightIsOn(equipment) ?? relayValue(stateBinding?.value);
  const isOn = relay === true;

  const shutterPositionBinding = isShutterFamily
    ? equipment.dataBindings.find((db) => db.category === "shutter_position")
    : null;
  const shutterPosition =
    shutterPositionBinding && typeof shutterPositionBinding.value === "number"
      ? shutterPositionBinding.value
      : null;
  // A door is open by its word, else its position (Sowel's spec 190).
  const resolvedDoorState: DoorState | null = isDoor ? doorState(equipment.dataBindings) : null;
  const shutterIsOpen =
    resolvedDoorState !== null
      ? isDoorOpenForCount(resolvedDoorState)
      : shutterPosition !== null && shutterPosition > 0;

  const sensorBindings = isSensor ? getSensorBindings(equipment.dataBindings) : [];
  const batteryBindings = isSensor ? getAllBatteryBindings(equipment.dataBindings) : [];

  const iconElement: ReactNode = isSensor
    ? getSensorIcon(equipment.dataBindings)
    : isShutter
      ? ShutterIcon({ size: 18, strokeWidth: 1.5, position: shutterPosition })
      : isAwning
        ? AwningIcon({ size: 22, state: shutterIsOpen ? "open" : "closed" })
        : isDoor
          ? createElement(shutterIsOpen ? DoorOpen : DoorClosed, { size: 18, strokeWidth: 1.5 })
          : isGate
            ? createElement(gateStateOf(equipment) === "open" ? DoorOpen : DoorClosed, {
                size: 18,
                strokeWidth: 1.5,
              })
            : TYPE_ICONS[equipment.type];

  // Sowel reads the active low-battery alert of the equipment's devices from its alerts store;
  // the box keeps no alert feed, so the alert is always absent and the tile shows the battery
  // from its own battery binding under 30 %.
  const batteryAlert: BatteryAlert | null = null;

  return {
    isLight,
    isSwitch,
    isWaterHeater,
    isWaterValve,
    isHeater,
    isEnergyMeter,
    isAppliance,
    isShutter,
    isAwning,
    isDoor,
    isShutterFamily,
    isGate,
    isPoolPump,
    isPoolCover,
    shutterIsOpen,
    isSensor,
    isThermostat,
    stateBinding,
    isOn,
    relay,
    sensorBindings,
    batteryBindings,
    batteryAlert,
    iconElement,
    running: isRunning(equipment),
    // The tile takes its family's pale at rest and its fill while the equipment runs.
    iconColor: tileClasses(familyOf(equipment), isRunning(equipment)),
  };
}

/** Compute elapsed seconds from an ISO timestamp. */
export function computeElapsed(iso: string | null): number {
  if (!iso) return 0;
  const ts = iso.endsWith("Z") ? iso : `${iso}Z`;
  return Math.max(0, Math.floor((Date.now() - new Date(ts).getTime()) / 1000));
}

/** Elapsed seconds by the shared duration rule: « 45 s », « 2 min 30 s », « 35 min », « 1 h 05 ». */
export function formatElapsed(s: number): string {
  return formatDuration(s);
}

/** Format a data value for inline display: numbers by their unit's rule (lib/format). */
export function formatValue(value: unknown, unit?: string): string {
  if (
    value === null ||
    value === undefined ||
    typeof value === "boolean" ||
    typeof value === "number"
  ) {
    return formatDataValue(value, unit);
  }
  return String(value);
}
