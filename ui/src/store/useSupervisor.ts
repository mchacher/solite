// Solite's own (spec 092): the supervisor's status, read by an administrator's session so the
// safe-mode banner can show on every page. In memory only.
import { create } from "zustand";
import { getSupervisor, type Supervisor } from "../api/supervisor";

interface SupervisorState {
  status: Supervisor | null;
  fetch: () => Promise<void>;
}

export const useSupervisor = create<SupervisorState>((set) => ({
  status: null,
  fetch: async () => {
    try {
      set({ status: await getSupervisor() });
    } catch {
      // Not allowed, an older box without the route, or the network: a hint, never an error.
      // The last status stays.
    }
  },
}));
