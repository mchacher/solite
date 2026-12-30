// Solite's own file: whether the box still waits for the time (`clockSet: false` of
// `GET /api/v1/health`, told to a signed-in caller). Read at each opening of the live connection,
// and every 30 s while it waits: the box says nothing when its clock is set.
import { create } from "zustand";
import { API_BASE, fetchJSON } from "../api/client";
import { useAuth } from "./useAuth";

const AGAIN_MS = 30_000;

interface ClockState {
  waiting: boolean;
  fetch: () => Promise<void>;
  clear: () => void;
}

let timer: ReturnType<typeof setTimeout> | null = null;
/** Grows at each `clear()`: an answer that comes after it says nothing. */
let round = 0;

function stop(): void {
  if (timer) clearTimeout(timer);
  timer = null;
}

export const useClock = create<ClockState>((set, get) => ({
  waiting: false,
  fetch: async () => {
    stop();
    const mine = round;
    try {
      const health = await fetchJSON<{ clockSet?: boolean; version?: string }>(
        `${API_BASE}/health`,
      );
      if (mine !== round) return;
      // An answer with no version is a stranger's: the token has expired (the route never says
      // 401), so it says nothing of the clock. New tokens, and the next read tells.
      if (health.version !== undefined) set({ waiting: health.clockSet === false });
      else if (get().waiting) await useAuth.getState().refreshSession();
    } catch {
      // A hint, never an error: what was read before stays.
    }
    if (mine !== round) return;
    stop();
    if (get().waiting) timer = setTimeout(() => void get().fetch(), AGAIN_MS);
  },
  clear: () => {
    round++;
    stop();
    set({ waiting: false });
  },
}));
