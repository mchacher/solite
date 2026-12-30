// Written for Solite (spec 061) from Sowel's ui/src/store/useModes.ts (Sowel commit ac08a331). The
// store reads the list again after each change and on each live event: a mode's activation can
// switch off others of its group, which only the list says.
import { create } from "zustand";
import type { ModeWithDetails } from "../types";
import {
  getModes,
  createMode as apiCreate,
  updateMode as apiUpdate,
  deleteMode as apiDelete,
  activateMode as apiActivate,
  deactivateMode as apiDeactivate,
  type ModeInput,
} from "../api";
import { apiErrorText } from "../lib/api-error";
import { liveRead } from "../lib/live-read";

interface ModesState {
  modes: ModeWithDetails[];
  loading: boolean;
  error: string | null;
  loaded: boolean;

  fetchModes: () => Promise<void>;
  createMode: (data: ModeInput) => Promise<void>;
  updateMode: (id: string, data: Partial<ModeInput>) => Promise<void>;
  deleteMode: (id: string) => Promise<void>;
  activateMode: (id: string) => Promise<void>;
  deactivateMode: (id: string) => Promise<void>;
  /** Any `mode.*` event. */
  handleModeEvent: () => void;
}

const reading = liveRead<ModeWithDetails[]>();

export const useModes = create<ModesState>((set, get) => ({
  modes: [],
  loading: false,
  error: null,
  loaded: false,

  fetchModes: async () => {
    set({ loading: true, error: null });
    await reading.run(
      getModes,
      (modes) => set({ modes, loading: false, loaded: true }),
      (err) => set({ loading: false, error: apiErrorText(err) }),
    );
  },

  createMode: async (data) => {
    await apiCreate(data);
    await get().fetchModes();
  },

  updateMode: async (id, data) => {
    await apiUpdate(id, data);
    await get().fetchModes();
  },

  deleteMode: async (id) => {
    await apiDelete(id);
    await get().fetchModes();
  },

  activateMode: async (id) => {
    await apiActivate(id);
    await get().fetchModes();
  },

  deactivateMode: async (id) => {
    await apiDeactivate(id);
    await get().fetchModes();
  },

  handleModeEvent: () => {
    void get().fetchModes();
  },
}));
