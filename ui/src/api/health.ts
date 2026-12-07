// Solite's own (spec 112, D140): the box's health over time, `GET /system/health`.
import { API_BASE, fetchJSON } from "./client";

/** Two thresholds. Lower is worse for the memories and the RSSI (red under `error`, orange under
 * `warning`); higher is worse for the lock wait and the minutes down (red above `error`, orange
 * from `warning`). */
export interface HealthBand {
  warning: number;
  error: number;
}

export interface HealthRestart {
  /** A restart reason's text (`power-on`, `watchdog`...), or `other` past the four named. */
  reason: string;
  count: number;
}

export type HealthLink =
  { kind: "wifi"; worstRssi: number | null } | { kind: "ethernet"; downMin: number } | null;

/** One local day; `null` where the platform reads nothing (the Mac's memories). */
export interface HealthDay {
  /** `YYYY-MM-DD`, the home's time zone. */
  date: string;
  internalMinKb: number | null;
  psramMinKb: number | null;
  lockMaxMs: number | null;
  uptimeMin: number;
  restarts: HealthRestart[];
  /** The restarts that are incidents (the supervisor counts them toward the safe mode). */
  incidents: number;
  flashWrites: number | null;
  link: HealthLink;
  /** The day so far. */
  today?: boolean;
}

export type HealthVerdict =
  | { kind: "empty" }
  | { kind: "stable"; days: number }
  | {
      kind: "watch";
      signal:
        | "restarts"
        | "internalLow"
        | "internalDown"
        | "psramLow"
        | "lockSlow"
        | "wifiWeak"
        | "ethernetDown";
      value: number;
      days: number;
    };

/** `GET /system/health`: 48 half hours from `from` (`null`: not measured), the days newest first. */
export interface Health {
  series: {
    internalKb: (number | null)[];
    psramKb: (number | null)[];
    lockMs: (number | null)[];
    /** The lowest RSSI (dBm) on Wi-Fi, the minutes down on Ethernet. */
    link: (number | null)[];
  };
  step: "PT30M";
  from: string;
  linkKind: "wifi" | "ethernet" | null;
  limits: {
    internalKb: HealthBand;
    psramKb: HealthBand | null;
    lockMs: HealthBand;
    rssiDbm: HealthBand;
    downMin: HealthBand;
  };
  /** The dashed line of each chart. */
  floors: { internalKb: number; psramKb: number; lockMs: number; rssiDbm: number };
  days: HealthDay[];
  verdict: HealthVerdict;
}

export async function getHealthTrends(): Promise<Health> {
  return fetchJSON<Health>(`${API_BASE}/system/health`);
}
