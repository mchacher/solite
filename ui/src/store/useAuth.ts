// Ported from Sowel ui/src/store/useAuth.ts (Sowel commit 5da84dc1): the session, the tokens in
// `localStorage` under Sowel's keys, a refresh on 401. Cuts: the second factor and the trusted
// device. Spec 077 (Sowel commit e706a146): `updatePreferences`, `fetchMe` and `changePassword`;
// the `User` comes with every login, setup and refresh answer, so the role is known after a reload.
// Spec 078: the account's language is applied at login, setup and the first refresh of a page load.
// Added: one refresh in flight at a time (the live connection and the client share it), a refused
// refresh that adopts the tokens another tab wrote meanwhile, and `setupRequired`, set again when
// the host says the home was reset.
import { create } from "zustand";
import type { User, UserPreferences } from "../types";
import {
  authLogin,
  authLogout,
  authRefresh,
  authSetup,
  changeMyPassword,
  factoryReset,
  getAuthStatus,
  getMe,
  updateMyPreferences,
} from "../api/auth";
import { changeLanguage } from "../i18n";
import { ApiError, setAccessToken, setOnSetupRequired, setOnUnauthorized } from "../api/client";

interface AuthState {
  user: User | null;
  isAuthenticated: boolean;
  /** `null` until the first answer of `GET /auth/status`. */
  setupRequired: boolean | null;
  /** The box had a home and its files are gone (the host says so until an account is made). */
  homeLost: boolean;
  loading: boolean;
  /** The status could not be read (the host is unreachable). */
  unreachable: boolean;
  /** The account's language was applied since the page loaded (a later refresh applies none). */
  languageApplied: boolean;

  checkStatus: () => Promise<void>;
  login: (username: string, password: string) => Promise<void>;
  setup: (data: {
    username: string;
    password: string;
    displayName: string;
    language?: "fr" | "en";
  }) => Promise<void>;
  logout: () => Promise<void>;
  /** Asks for new tokens; true when it worked. Concurrent calls share one request. */
  refreshSession: () => Promise<boolean>;
  updatePreferences: (prefs: UserPreferences) => Promise<void>;
  fetchMe: () => Promise<void>;
  /** Changes the password and adopts the fresh session the host answers with. */
  changePassword: (currentPassword: string, newPassword: string) => Promise<void>;
  /** Erases the home and the account, then shows the first-start screen. */
  factoryReset: () => Promise<void>;
}

const STORAGE_KEY_ACCESS = "sowel_access_token";
const STORAGE_KEY_REFRESH = "sowel_refresh_token";

function saveTokens(accessToken: string, refreshToken: string): void {
  localStorage.setItem(STORAGE_KEY_ACCESS, accessToken);
  localStorage.setItem(STORAGE_KEY_REFRESH, refreshToken);
  setAccessToken(accessToken);
}

function clearTokens(): void {
  localStorage.removeItem(STORAGE_KEY_ACCESS);
  localStorage.removeItem(STORAGE_KEY_REFRESH);
  setAccessToken(null);
}

function getStoredRefreshToken(): string | null {
  return localStorage.getItem(STORAGE_KEY_REFRESH);
}

/** The language the account keeps, applied and stored in `solite_language` (it follows the person). */
function applyAccountLanguage(user: User): void {
  const language = user.preferences?.language;
  if (language === "en" || language === "fr") changeLanguage(language);
}

let inFlight: Promise<boolean> | null = null;

/** The next try of a page load the host could not answer, and how many were made. */
let statusTimer: ReturnType<typeof setTimeout> | null = null;
let statusTries = 0;

export function cancelStatusRetry(): void {
  if (statusTimer) clearTimeout(statusTimer);
  statusTimer = null;
  statusTries = 0;
}

/** True while tokens are kept: a passing failure of a refresh leaves them. */
export function hasSession(): boolean {
  return getStoredRefreshToken() !== null;
}

export const useAuth = create<AuthState>((set, get) => {
  const stored = localStorage.getItem(STORAGE_KEY_ACCESS);
  if (stored) setAccessToken(stored);

  // A 401: one refresh; a refused one has already cleared the tokens (the login screen shows).
  setOnUnauthorized(() => get().refreshSession());
  // A 403 `setupRequired`: the home was reset from elsewhere.
  setOnSetupRequired(() => {
    clearTokens();
    set({
      user: null,
      isAuthenticated: false,
      setupRequired: true,
      homeLost: false,
      loading: false,
    });
  });

  return {
    user: null,
    isAuthenticated: false,
    setupRequired: null,
    homeLost: false,
    loading: true,
    unreachable: false,
    languageApplied: false,

    checkStatus: async () => {
      if (statusTimer) clearTimeout(statusTimer);
      statusTimer = null;
      // `unreachable` stays while a new try runs: the screen does not blink.
      set({ loading: true });
      // Tried again by itself, waiting longer each time, 30 s at most.
      const unreachable = () => {
        set({ loading: false, unreachable: true });
        const wait = Math.min(2000 * 2 ** statusTries++, 30_000);
        statusTimer = setTimeout(() => void get().checkStatus(), wait);
      };
      const answered = (state: Partial<AuthState>) => {
        statusTries = 0;
        set({ ...state, loading: false, unreachable: false });
      };
      try {
        const { setupRequired, homeLost = false } = await getAuthStatus();
        set({ homeLost });
        if (setupRequired) {
          clearTokens();
          answered({ setupRequired: true, isAuthenticated: false });
          return;
        }
        set({ setupRequired: false });
        // Restore the session from the stored tokens. A passing refusal keeps them: that is not
        // the login screen.
        if (getStoredRefreshToken()) {
          if (await get().refreshSession()) answered({});
          else if (hasSession()) unreachable();
          else answered({ isAuthenticated: false });
          return;
        }
        answered({ isAuthenticated: false });
      } catch {
        set({ setupRequired: null });
        unreachable();
      }
    },

    login: async (username, password) => {
      const tokens = await authLogin(username, password);
      saveTokens(tokens.accessToken, tokens.refreshToken);
      applyAccountLanguage(tokens.user);
      set({ user: tokens.user, isAuthenticated: true, loading: false, languageApplied: true });
    },

    setup: async (data) => {
      const tokens = await authSetup(data);
      saveTokens(tokens.accessToken, tokens.refreshToken);
      applyAccountLanguage(tokens.user);
      set({
        user: tokens.user,
        isAuthenticated: true,
        setupRequired: false,
        homeLost: false,
        loading: false,
        languageApplied: true,
      });
    },

    logout: async () => {
      const refreshToken = getStoredRefreshToken();
      if (refreshToken) {
        try {
          await authLogout(refreshToken);
        } catch {
          // The session ends here whatever the host answers.
        }
      }
      clearTokens();
      set({ user: null, isAuthenticated: false });
    },

    refreshSession: () => {
      if (inFlight) return inFlight;
      const refreshToken = getStoredRefreshToken();
      if (!refreshToken) {
        clearTokens();
        set({ user: null, isAuthenticated: false, loading: false });
        return Promise.resolve(false);
      }
      const renew = (token: string, again: boolean): Promise<boolean> =>
        authRefresh(token)
          .then((tokens) => {
            saveTokens(tokens.accessToken, tokens.refreshToken);
            // Only the first refresh of a page load: a later one must not revert a choice whose
            // request failed.
            if (!get().languageApplied) applyAccountLanguage(tokens.user);
            set({
              user: tokens.user,
              isAuthenticated: true,
              loading: false,
              languageApplied: true,
            });
            return true;
          })
          .catch((err: unknown) => {
            // Only the host's refusal ends the session; a busy host or a lost connection keeps
            // the tokens (the 30-day refresh token may still be good).
            if (!(err instanceof ApiError && err.status === 401)) {
              set({ loading: false });
              return false;
            }
            const stored = getStoredRefreshToken();
            if (!stored || stored === token) {
              clearTokens();
              set({ user: null, isAuthenticated: false, loading: false });
              return false;
            }
            // Another tab renewed first: its tokens are the session's now, never cleared here.
            setAccessToken(localStorage.getItem(STORAGE_KEY_ACCESS));
            if (get().isAuthenticated) {
              set({ loading: false });
              return true;
            }
            // A page still loading has no user yet: one renewal with the other tab's token.
            if (!again) return renew(stored, true);
            set({ loading: false });
            return false;
          });
      inFlight = renew(refreshToken, false).finally(() => {
        inFlight = null;
      });
      return inFlight;
    },

    changePassword: async (currentPassword, newPassword) => {
      const tokens = await changeMyPassword(currentPassword, newPassword);
      saveTokens(tokens.accessToken, tokens.refreshToken);
      set({ user: tokens.user, isAuthenticated: true });
    },

    updatePreferences: async (prefs) => {
      set({ user: await updateMyPreferences(prefs) });
    },

    fetchMe: async () => {
      try {
        set({ user: await getMe() });
      } catch {
        // The page keeps what it has.
      }
    },

    factoryReset: async () => {
      await factoryReset();
      clearTokens();
      set({
        user: null,
        isAuthenticated: false,
        setupRequired: true,
        homeLost: false,
        loading: false,
      });
    },
  };
});
