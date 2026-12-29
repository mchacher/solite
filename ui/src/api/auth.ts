// Ported from Sowel ui/src/api/auth.ts (Sowel commit 5da84dc1; the `/me` calls from commit e706a146,
// spec 077): status, setup, login, refresh, logout and the person's own account (`/me`), without the
// second factor, the trusted device, the API tokens and the MFA calls. Logout carries the token (Solite's
// gate, spec 029 R4); `factoryReset` is Solite's own route (D48).
import type { AuthTokens, User, UserPreferences } from "../types";
import { API_BASE, fetchJSON, fetchPublic, fetchSession } from "./client";

export async function getAuthStatus(): Promise<{ setupRequired: boolean; homeLost?: boolean }> {
  // `homeLost` is Solite's: the box had a home and its files are gone.
  return fetchPublic(`${API_BASE}/auth/status`);
}

export async function authSetup(data: {
  username: string;
  password: string;
  displayName: string;
  language?: "fr" | "en";
}): Promise<AuthTokens> {
  return fetchPublic(`${API_BASE}/auth/setup`, { method: "POST", body: JSON.stringify(data) });
}

export async function authLogin(username: string, password: string): Promise<AuthTokens> {
  return fetchPublic(`${API_BASE}/auth/login`, {
    method: "POST",
    body: JSON.stringify({ username, password }),
  });
}

export async function authRefresh(refreshToken: string): Promise<AuthTokens> {
  return fetchPublic(`${API_BASE}/auth/refresh`, {
    method: "POST",
    body: JSON.stringify({ refreshToken }),
  });
}

export async function authLogout(refreshToken: string): Promise<void> {
  return fetchSession(`${API_BASE}/auth/logout`, {
    method: "POST",
    body: JSON.stringify({ refreshToken }),
  });
}

/** Erases the home and the account (204). The host asks for the box's confirmation first (403). */
export async function factoryReset(): Promise<void> {
  return fetchJSON(`${API_BASE}/system/factory-reset`, { method: "POST", body: "{}" });
}

// Current user, Sowel's `getMe`, `updateMe`, `updateMyPreferences` and `changeMyPassword`.

export async function getMe(): Promise<User> {
  return fetchJSON<User>(`${API_BASE}/me`);
}

export async function updateMe(data: { displayName: string }): Promise<User> {
  return fetchJSON<User>(`${API_BASE}/me`, { method: "PUT", body: JSON.stringify(data) });
}

export async function updateMyPreferences(preferences: UserPreferences): Promise<User> {
  return fetchJSON<User>(`${API_BASE}/me/preferences`, {
    method: "PUT",
    body: JSON.stringify({ preferences }),
  });
}

/** The host ends every session of the account and answers with a fresh one, which the caller adopts. */
export async function changeMyPassword(
  currentPassword: string,
  newPassword: string,
): Promise<AuthTokens> {
  return fetchJSON<AuthTokens>(`${API_BASE}/me/password`, {
    method: "PUT",
    body: JSON.stringify({ currentPassword, newPassword }),
  });
}
