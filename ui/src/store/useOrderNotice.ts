// Solite's own file: the one line that says an order did not happen, for the dashboard's tiles,
// sheets and the room commands (the rows of a room and the equipment page show their own).
import { create } from "zustand";

/** How long the line stays, in milliseconds. */
export const NOTICE_MS = 5000;

interface OrderNoticeState {
  notice: string | null;
  show: (notice: string) => void;
  clear: () => void;
}

let timer: ReturnType<typeof setTimeout> | null = null;

export const useOrderNotice = create<OrderNoticeState>((set) => ({
  notice: null,
  show: (notice) => {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => set({ notice: null }), NOTICE_MS);
    set({ notice });
  },
  clear: () => {
    if (timer) clearTimeout(timer);
    timer = null;
    set({ notice: null });
  },
}));
