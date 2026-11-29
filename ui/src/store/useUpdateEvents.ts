// Sowel's `system.update.*` events (spec 065), as the box sends them over the live stream: what the
// Firmware update card shows while an update is installed, and when a check finds a release.
import { create } from "zustand";

interface UpdateEventsState {
  /** The last `system.update.progress` message, `null` before one. */
  progress: string | null;
  /** The last `system.update.error` text, `null` when none (cleared when a new update starts). */
  error: string | null;
  /** The version of the last `system.update.available`, `null` before one. */
  available: string | null;
  clear: () => void;
}

export const useUpdateEvents = create<UpdateEventsState>((set) => ({
  progress: null,
  error: null,
  available: null,
  clear: () => set({ progress: null, error: null }),
}));
