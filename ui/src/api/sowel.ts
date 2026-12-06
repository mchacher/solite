// Solite's own (spec 064, D91): the link with Sowel.
import { API_BASE, fetchJSON } from "./client";

/** `GET /system/sowel`. */
export interface SowelLink {
  attached: boolean;
  name: string | null;
  url: string | null;
  attachedAt: string | null;
  /** `http://<IPv4>` of the box on the home network, read on the request's connection; null off it. */
  boxAddress: string | null;
  /** `solite-<6 hex>.local`; null off the home network. */
  boxName: string | null;
  /** Attached and Sowel's client is connected now. */
  connected: boolean;
}

export async function getSowelLink(): Promise<SowelLink> {
  return fetchJSON(`${API_BASE}/system/sowel`);
}

/** `POST /system/sowel/pairing-code`: 6 digits, valid until `expiresAt`. */
export async function askPairingCode(): Promise<{ code: string; expiresAt: string }> {
  return fetchJSON(`${API_BASE}/system/sowel/pairing-code`, { method: "POST", body: "{}" });
}

export async function detachSowel(): Promise<void> {
  return fetchJSON(`${API_BASE}/system/sowel`, { method: "DELETE" });
}
