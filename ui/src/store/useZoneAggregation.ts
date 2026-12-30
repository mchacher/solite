// Ported from Sowel ui/src/store/useZoneAggregation.ts (Sowel commit 5da84dc1, UI 1.87.0). Unchanged.
import { create } from "zustand";
import type { ZoneAggregatedData } from "../types";
import { getZoneAggregation } from "../api";
import { apiErrorText } from "../lib/api-error";
import { liveRead } from "../lib/live-read";

interface ZoneAggregationState {
  data: Record<string, ZoneAggregatedData>;
  loading: boolean;
  error: string | null;

  fetchAggregation: () => Promise<void>;
  handleZoneDataChanged: (zoneId: string, aggregatedData: ZoneAggregatedData) => void;
}

const reading = liveRead<Record<string, ZoneAggregatedData>>();

export const useZoneAggregation = create<ZoneAggregationState>((set) => ({
  data: {},
  loading: false,
  error: null,

  fetchAggregation: async () => {
    set({ loading: true, error: null });
    await reading.run(
      getZoneAggregation,
      (data) => set({ data, loading: false }),
      (err) => set({ loading: false, error: apiErrorText(err) }),
    );
  },

  handleZoneDataChanged: (zoneId, aggregatedData) => {
    const patch = (data: Record<string, ZoneAggregatedData>) => ({
      ...data,
      [zoneId]: aggregatedData,
    });
    reading.record(zoneId, patch);
    set((state) => ({ data: patch(state.data) }));
  },
}));
