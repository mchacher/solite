// Ported from Sowel ui/src/api/zones.ts (Sowel commit 5da84dc1, UI 1.87.0). Cuts: everything but `getZones`, `getZoneAggregation`, `createZone`, `updateZone`, `deleteZone` and `executeZoneOrder`.
import type { Zone, ZoneWithChildren, ZoneAggregatedData } from "../types";
import { fetchJSON, API_BASE } from "./client";

// ============================================================
// Zones
// ============================================================

export async function getZones(): Promise<ZoneWithChildren[]> {
  return fetchJSON<ZoneWithChildren[]>(`${API_BASE}/zones`);
}

export async function getZoneAggregation(): Promise<Record<string, ZoneAggregatedData>> {
  return fetchJSON<Record<string, ZoneAggregatedData>>(`${API_BASE}/zones/aggregation`);
}

// `createZone`, `deleteZone` and `updateZone` are used by the Topology page (spec 018); `createZone`
// takes Sowel's full body. Same routes and bodies as Sowel's.
export interface ZoneInput {
  name: string;
  parentId?: string | null;
  description?: string;
}

export async function createZone(data: ZoneInput): Promise<Zone> {
  return fetchJSON<Zone>(`${API_BASE}/zones`, { method: "POST", body: JSON.stringify(data) });
}

export async function updateZone(id: string, data: Partial<ZoneInput>): Promise<Zone> {
  return fetchJSON<Zone>(`${API_BASE}/zones/${id}`, { method: "PUT", body: JSON.stringify(data) });
}

export async function deleteZone(id: string): Promise<void> {
  return fetchJSON<void>(`${API_BASE}/zones/${id}`, { method: "DELETE" });
}

/** Sowel's `executeZoneOrder` (spec 072): a zone order for the zone and its sub-zones; `value` for the keys that take one. */
export async function executeZoneOrder(
  zoneId: string,
  orderKey: string,
  value?: unknown,
): Promise<{ executed: number; errors: number }> {
  return fetchJSON<{ executed: number; errors: number }>(
    `${API_BASE}/zones/${zoneId}/orders/${orderKey}`,
    {
      method: "POST",
      ...(value !== undefined && { body: JSON.stringify({ value }) }),
    },
  );
}
