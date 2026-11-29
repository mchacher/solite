// Written for Solite (spec 061, 071) from Sowel's ui/src/api/modes.ts (Sowel commit ac08a331). Cuts:
// the triggers and the calendar (not served by the box).
import type { Mode, ModeWithDetails, ZoneModeImpact, ZoneModeImpactAction } from "../types";
import { fetchJSON, API_BASE } from "./client";

/** Sowel's body of `POST /modes` and `PUT /modes/:id`; `group: null` leaves the group. */
export interface ModeInput {
  name: string;
  icon?: string | null;
  description?: string | null;
  group?: string | null;
}

export async function getModes(): Promise<ModeWithDetails[]> {
  return fetchJSON<ModeWithDetails[]>(`${API_BASE}/modes`);
}

export async function createMode(data: ModeInput): Promise<Mode> {
  return fetchJSON<Mode>(`${API_BASE}/modes`, { method: "POST", body: JSON.stringify(data) });
}

export async function updateMode(id: string, data: Partial<ModeInput>): Promise<Mode> {
  return fetchJSON<Mode>(`${API_BASE}/modes/${id}`, { method: "PUT", body: JSON.stringify(data) });
}

export async function deleteMode(id: string): Promise<void> {
  return fetchJSON<void>(`${API_BASE}/modes/${id}`, { method: "DELETE" });
}

export async function activateMode(id: string): Promise<void> {
  await fetchJSON<{ ok: boolean }>(`${API_BASE}/modes/${id}/activate`, { method: "POST" });
}

export async function deactivateMode(id: string): Promise<void> {
  await fetchJSON<{ ok: boolean }>(`${API_BASE}/modes/${id}/deactivate`, { method: "POST" });
}

/** Sets what a mode does in a zone (Sowel's upsert: the pair's impact is replaced). */
export async function setModeImpact(
  modeId: string,
  zoneId: string,
  actions: ZoneModeImpactAction[],
): Promise<ZoneModeImpact> {
  return fetchJSON<ZoneModeImpact>(`${API_BASE}/modes/${modeId}/impacts/${zoneId}`, {
    method: "PUT",
    body: JSON.stringify({ actions }),
  });
}

export async function removeModeImpact(modeId: string, zoneId: string): Promise<void> {
  return fetchJSON<void>(`${API_BASE}/modes/${modeId}/impacts/${zoneId}`, { method: "DELETE" });
}
