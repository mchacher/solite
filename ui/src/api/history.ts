// Ported from Sowel ui/src/api/history.ts (Sowel commit 5da84dc1, UI 1.87.0). Cuts: everything but
// `getSparklineData` (the box serves the 24 h sparkline, the aliases and the series: spec 067; the
// interface draws the sparkline only).
import { fetchJSON, API_BASE } from "./client";

export async function getSparklineData(
  equipmentId: string,
  alias: string,
): Promise<{ values: number[] }> {
  return fetchJSON<{ values: number[] }>(`${API_BASE}/history/sparkline/${equipmentId}/${alias}`);
}
