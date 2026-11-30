// Solite's own (spec 036, D58; the card is spec 065): the supervisor's status.
import { API_BASE, fetchJSON } from "./client";

/** `GET /system/supervisor`. */
export interface Supervisor {
  /** `normal`, `safe` (engine stopped, API up) or `safe-bare` (home files not read). */
  mode: "normal" | "safe" | "safe-bare";
  /**
   * A restart reason's text, or `power-on`: `radio-stopped`, `radio-silent`, `radio-start`,
   * `engine-error`, `panic`, `watchdog`, `brown-out`, `unexpected`, `asked`, `safe-mode-retry`, and
   * a stuck thread: `script-stuck`, `recipe-stuck`, `live-stuck`, `workers-stuck`, `server-stuck`.
   */
  bootCause: string;
  /** The last reason but `asked` and `safe-mode-retry` since the power-on. */
  lastIncident: string | null;
  restartsLastHour: number;
  restartsLastDay: number;
}

export async function getSupervisor(): Promise<Supervisor> {
  return fetchJSON<Supervisor>(`${API_BASE}/system/supervisor`);
}
