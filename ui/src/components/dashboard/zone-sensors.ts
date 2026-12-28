// Ported from Sowel ui/src/components/dashboard/zone-sensors.ts (commit 820bed31), without the motion
// (Solite's tile does not show it), and the thermostats' part of its zone-orders.ts (1fea8672).
import type { EquipmentWithDetails } from "../../types";
import { isBooleanActive } from "../equipments/sensorUtils";

/** The alarms a zone tells before any reading, the most urgent first. */
const SENSOR_ALERTS = ["smoke", "water_leak"] as const;
export type SensorAlert = (typeof SENSOR_ALERTS)[number];

export const SENSOR_ALERT_LABELS = {
  smoke: "aggregation.smoke",
  water_leak: "aggregation.waterLeak",
} as const satisfies Record<SensorAlert, string>;

export interface ZoneSensorsSummary {
  /** The kinds of detector in alert; empty when all is well. */
  alerts: SensorAlert[];
  avgTemp: number | null;
  avgHumidity: number | null;
}

const average = (values: number[]): number | null =>
  values.length > 0 ? values.reduce((a, b) => a + b, 0) / values.length : null;

/**
 * What a zone's Sensors tile sums up, on the tile, on the phone's card and in its sheet. An offline
 * sensor is left out, as in the zone's own aggregation: its last value would hold the alert for good.
 */
export function summarizeZoneSensors(equipments: EquipmentWithDetails[]): ZoneSensorsSummary {
  const bindings = equipments
    .filter((eq) => eq.status !== "offline")
    .flatMap((eq) => eq.dataBindings);
  const numbers = (category: string) =>
    bindings.flatMap((b) =>
      b.category === category && typeof b.value === "number" ? [b.value] : [],
    );
  return {
    alerts: SENSOR_ALERTS.filter((category) =>
      bindings.some((b) => b.category === category && isBooleanActive(b.category, b.value)),
    ),
    avgTemp: average(numbers("temperature")),
    avgHumidity: average(numbers("humidity")),
  };
}

/** Whether the device gives the thermostat its setpoint: a plug bound beside it does not. */
const isThermostatDevice = (eq: EquipmentWithDetails, deviceId: string): boolean =>
  eq.dataBindings.some((d) => d.deviceId === deviceId && d.category === "setpoint") ||
  eq.orderBindings.some((o) => o.deviceId === deviceId && o.category === "set_setpoint");

/**
 * Whether "Turn on" and "Turn off" reach a thermostat of the zone: as the core, the zone's order
 * goes to the on/off of a thermostat device, bound under `power`, never to a plug's relay beside
 * it, whatever its alias (spec 126).
 */
export const zoneHasThermostatSwitch = (equipments: readonly EquipmentWithDetails[]): boolean =>
  equipments.some(
    (eq) =>
      eq.type === "thermostat" &&
      eq.orderBindings.some(
        (o) =>
          o.category === "toggle_power" &&
          o.alias === "power" &&
          isThermostatDevice(eq, o.deviceId),
      ),
  );
