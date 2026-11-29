// Subset of Sowel ui/src/components/equipments/setpoint.ts (Sowel commit 5da84dc1, UI 1.87.0): the
// thermostat's setpoint reading (`resolveSetpoint`, `SETPOINT_STEP`) and the commit delay
// (`setpointCommitDelay` and its constants), copied unchanged. Cut: the pool heat pump's setpoint,
// the zone's bounds and the mobile card's state line (the box has none of those).
import type { Device, EquipmentWithDetails } from "../../types";

/**
 * Spec 196, slice 8a: one reading of an equipment's setpoint, shared by every surface that shows
 * or steps it.
 */
export const SETPOINT_STEP = 0.5;

export interface ResolvedSetpoint {
  /** The device's setpoint, null when unbound or not reported yet. */
  value: number | null;
  /** The order alias to send, null when the setpoint cannot be changed. */
  order: string | null;
  min: number;
  max: number;
  step: number;
}

type SetpointEquipment = Pick<EquipmentWithDetails, "type" | "dataBindings" | "orderBindings">;

/**
 * A thermostat's setpoint is its core `setpoint` alias (spec 177: the core is alias-based, and a
 * vendor extra may carry a `setpoint` category of its own). Bounds come from the order, else
 * 16 to 30 degrees.
 */
export function resolveSetpoint(equipment: SetpointEquipment): ResolvedSetpoint {
  const data = equipment.dataBindings.find((b) => b.alias === "setpoint");
  const order = equipment.orderBindings.find((o) => o.alias === "setpoint");
  return {
    value: typeof data?.value === "number" ? data.value : null,
    order: order?.alias ?? null,
    min: order?.min ?? 16,
    max: order?.max ?? 30,
    step: SETPOINT_STEP,
  };
}

/** A cloud API takes one value per poll and counts every request. */
export const CLOUD_COMMIT_DELAY_MS = 600;
/** A device on the local network answers at once: wait only for a burst of taps. */
export const LOCAL_COMMIT_DELAY_MS = 150;

/**
 * Integrations that reach their devices through the vendor's cloud. Sowel has no cloud/local flag
 * in its plugin metadata: the list is explicit, by integration id, and a plugin missing from it is
 * local.
 */
export const CLOUD_INTEGRATIONS: ReadonlySet<string> = new Set([
  "panasonic_cc",
  "mcz_maestro",
  "legrand_control",
  "legrand_energy",
  "netatmo_weather",
  "netatmo_camera",
  "smartthings",
  "renault",
  "weather-forecast",
]);

type DeviceIndex = Readonly<Record<string, Pick<Device, "integrationId">>>;

/**
 * How long a stepper waits after the last tap before it sends the one order. Cloud when any device
 * behind the equipment's orders is cloud-bound, or when a device is not known yet (the safe side
 * for a rate-limited API); local otherwise.
 */
type OrderSource = Pick<EquipmentWithDetails, "orderBindings">;

export function setpointCommitDelay(
  equipment: OrderSource | readonly OrderSource[],
  devices: DeviceIndex,
): number {
  const list: readonly OrderSource[] = "orderBindings" in equipment ? [equipment] : equipment;
  const deviceIds = new Set(list.flatMap((eq) => eq.orderBindings.map((o) => o.deviceId)));
  if (deviceIds.size === 0) return CLOUD_COMMIT_DELAY_MS;
  for (const id of deviceIds) {
    const integrationId = devices[id]?.integrationId;
    if (integrationId === undefined || CLOUD_INTEGRATIONS.has(integrationId)) {
      return CLOUD_COMMIT_DELAY_MS;
    }
  }
  return LOCAL_COMMIT_DELAY_MS;
}
