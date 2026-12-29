// Ported from Sowel ui/src/store/useRecipes.ts (Sowel commit 5da84dc1, UI 1.87.0). Cuts: `getLog` (the journal reads its log through the API itself); the coalesced refetch on the
// `recipe.instance.*` events lives in `useLive.ts`, which names the events.
import { create } from "zustand";
import type { RecipeInfo, RecipeInstance } from "../types";
import {
  getRecipes,
  getRecipeInstances,
  createRecipeInstance,
  updateRecipeInstance,
  deleteRecipeInstance,
  enableRecipeInstance,
  disableRecipeInstance,
  sendRecipeInstanceAction,
} from "../api";
import { apiErrorText } from "../lib/api-error";
import { liveRead } from "../lib/live-read";

interface RecipesState {
  recipes: RecipeInfo[];
  /** False until the first read of `GET /recipes` succeeds: an empty list then means "not read yet", not "none installed". */
  recipesLoaded: boolean;
  /** True once a first read and its one retry have both failed (the panel then offers a retry). */
  recipesFailed: boolean;
  instances: RecipeInstance[];
  loading: boolean;
  error: string | null;
  fetchRecipes: () => Promise<void>;
  fetchInstances: () => Promise<void>;
  createInstance: (recipeId: string, params: Record<string, unknown>) => Promise<RecipeInstance>;
  updateInstance: (instanceId: string, params: Record<string, unknown>) => Promise<void>;
  deleteInstance: (instanceId: string) => Promise<void>;
  enableInstance: (instanceId: string) => Promise<void>;
  disableInstance: (instanceId: string) => Promise<void>;
  sendAction: (
    instanceId: string,
    action: string,
    payload?: Record<string, unknown>,
  ) => Promise<void>;
}

/** The delay before the one retry of a failed first read of the recipes. */
const RECIPES_RETRY_MS = 2000;
let retried = false;

const reading = liveRead<RecipeInstance[]>();

export const useRecipes = create<RecipesState>((set, get) => ({
  recipes: [],
  recipesLoaded: false,
  recipesFailed: false,
  instances: [],
  loading: false,
  error: null,

  fetchRecipes: async () => {
    try {
      const recipes = await getRecipes();
      retried = false;
      set({ recipes, recipesLoaded: true, recipesFailed: false });
    } catch {
      // The room page works without the panel. A failed first read is tried once more after 2 s
      // (the box may be busy opening the page); if that fails too, the panel offers a retry button.
      if (get().recipesLoaded) return;
      if (!retried) {
        retried = true;
        setTimeout(() => {
          if (!get().recipesLoaded) void get().fetchRecipes();
        }, RECIPES_RETRY_MS);
      } else {
        set({ recipesFailed: true });
      }
    }
  },

  fetchInstances: async () => {
    set({ loading: true, error: null });
    await reading.run(
      getRecipeInstances,
      (instances) => set({ instances, loading: false }),
      (err) => set({ loading: false, error: apiErrorText(err) }),
    );
  },

  // The page reads the list again at once after its own request, it does not wait for the event.
  createInstance: async (recipeId, params) => {
    const instance = await createRecipeInstance(recipeId, params);
    await get().fetchInstances();
    return instance;
  },

  updateInstance: async (instanceId, params) => {
    await updateRecipeInstance(instanceId, params);
    await get().fetchInstances();
  },

  deleteInstance: async (instanceId) => {
    await deleteRecipeInstance(instanceId);
    await get().fetchInstances();
  },

  enableInstance: async (instanceId) => {
    await enableRecipeInstance(instanceId);
    await get().fetchInstances();
  },

  disableInstance: async (instanceId) => {
    await disableRecipeInstance(instanceId);
    await get().fetchInstances();
  },

  sendAction: async (instanceId, action, payload) => {
    await sendRecipeInstanceAction(instanceId, action, payload);
  },
}));
