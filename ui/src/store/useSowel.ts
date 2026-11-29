// Solite's own (spec 064, D91): whether the box is attached to a Sowel. While it is, the
// interface reads only: the API client refuses the writes (`setReadOnly`).
import { create } from "zustand";
import { detachSowel, getSowelLink, type SowelLink } from "../api/sowel";
import { setReadOnly } from "../api/client";

interface SowelState {
  link: SowelLink | null;
  fetch: () => Promise<void>;
  detach: () => Promise<void>;
}

export const useSowel = create<SowelState>((set) => ({
  link: null,
  fetch: async () => {
    try {
      const link = await getSowelLink();
      setReadOnly(link.attached);
      set({ link });
    } catch {
      // Not logged in yet, or an older box without the route: the interface stays editable.
    }
  },
  detach: async () => {
    await detachSowel();
    setReadOnly(false);
    set({ link: { attached: false, name: null, url: null, attachedAt: null } });
  },
}));
