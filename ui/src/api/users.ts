// Ported from Sowel ui/src/api/auth.ts (Sowel commit e706a146, "User management (admin)"): the
// `/users` calls. Cut: `adminResetUserMfa` (no second factor on the box).
import type { User } from "../types";
import { API_BASE, fetchJSON } from "./client";

export async function getUsers(): Promise<User[]> {
  return fetchJSON<User[]>(`${API_BASE}/users`);
}

export async function createUser(data: {
  username: string;
  password: string;
  displayName: string;
  role: string;
}): Promise<User> {
  return fetchJSON<User>(`${API_BASE}/users`, { method: "POST", body: JSON.stringify(data) });
}

export async function updateUser(
  id: string,
  data: { displayName?: string; role?: string; enabled?: boolean },
): Promise<User> {
  return fetchJSON<User>(`${API_BASE}/users/${id}`, { method: "PUT", body: JSON.stringify(data) });
}

export async function deleteUser(id: string): Promise<void> {
  return fetchJSON<void>(`${API_BASE}/users/${id}`, { method: "DELETE" });
}
