// Ported from Sowel ui/src/api/history.ts (Sowel commit 5da84dc1, UI 1.87.0). Cuts: the status,
// retention, bindings and zone calls (the box has none: spec 116 serves the equipment's aliases,
// the series and the 24 h sparkline). `getHistory` is the box's own: the aliases that have a series.
import { fetchJSON, API_BASE } from "./client";

export interface HistoryPoint {
  time: string;
  value: number;
  /** The least and greatest 5-minute mean of the hour or the day (`1h` and `1d` answers). */
  min?: number;
  max?: number;
}

export type HistoryResolution = "raw" | "1h" | "1d";

export interface HistoryResult {
  points: HistoryPoint[];
  resolution: HistoryResolution;
  dataType?: string;
  category?: string;
}

export async function getSparklineData(
  equipmentId: string,
  alias: string,
): Promise<{ values: number[] }> {
  return fetchJSON<{ values: number[] }>(`${API_BASE}/history/sparkline/${equipmentId}/${alias}`);
}

/** The aliases of an equipment that have a series in the box's store. */
export async function getHistory(equipmentId: string): Promise<{ aliases: string[] }> {
  return fetchJSON<{ aliases: string[] }>(`${API_BASE}/history/${equipmentId}`);
}

export async function getHistoryData(
  equipmentId: string,
  alias: string,
  params: { from: string; to?: string; aggregation?: "auto" | "raw" | "1h" | "1d" },
): Promise<HistoryResult> {
  const query = new URLSearchParams({ from: params.from });
  if (params.to) query.set("to", params.to);
  query.set("aggregation", params.aggregation ?? "auto");
  return fetchJSON<HistoryResult>(
    `${API_BASE}/history/${equipmentId}/${encodeURIComponent(alias)}?${query.toString()}`,
  );
}
