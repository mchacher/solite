// Solite's own (spec 064, D91; spec 100, D125): whether the box is attached to a Sowel, for the
// Settings card. Attached or not, the interface is the same: the box is the owner of its annex.
import { create } from "zustand";
import { detachSowel, getSowelLink, type SowelLink } from "../api/sowel";

interface SowelState {
  link: SowelLink | null;
  fetch: () => Promise<void>;
  detach: () => Promise<void>;
}

export const useSowel = create<SowelState>((set) => ({
  link: null,
  fetch: async () => {
    try {
      set({ link: await getSowelLink() });
    } catch {
      // Not logged in yet, or an older box without the route: the card shows nothing.
    }
  },
  detach: async () => {
    await detachSowel();
    set((state) => ({
      link: {
        attached: false,
        name: null,
        url: null,
        attachedAt: null,
        boxAddress: state.link?.boxAddress ?? null,
        boxName: state.link?.boxName ?? null,
        connected: false,
      },
    }));
  },
}));
