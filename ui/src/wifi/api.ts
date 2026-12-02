// The setup hotspot's three routes (spec 101, R3.4): plain `fetch`, no session, no store. A poll
// that gets no answer in 5 s fails, so a phone that dropped off the hotspot is noticed.

export interface Network {
  ssid: string;
  /** 0 to 4 bars. */
  signal: number;
  secure: boolean;
}

export type JoinError = "wrongPassword" | "notFound" | "noAddress" | "failed";

export interface Status {
  state: "open" | "joining" | "joined" | "failed";
  error: JoinError | null;
  name: string;
  address: string | null;
  saved: boolean;
  closesIn: number;
  windowLeft: number;
}

/** A refusal of the box: its HTTP status and its own words. */
export class WifiApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

const BASE = "/api/v1/system/wifi";
const TIMEOUT_MS = 5000;

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  const signal =
    typeof AbortSignal.timeout === "function" ? AbortSignal.timeout(TIMEOUT_MS) : undefined;
  const response = await fetch(path, { ...init, signal });
  const text = await response.text();
  let body: unknown;
  try {
    body = text ? JSON.parse(text) : null;
  } catch {
    body = null;
  }
  if (!response.ok) {
    const message = (body as { error?: string } | null)?.error ?? `HTTP ${response.status}`;
    throw new WifiApiError(response.status, message);
  }
  return body as T;
}

export const getStatus = () => call<Status>(BASE);

export async function getNetworks(
  refresh: boolean,
): Promise<{ networks: Network[]; scanning: boolean }> {
  return call(refresh ? `${BASE}/networks?refresh=true` : `${BASE}/networks`);
}

export const join = (ssid: string, password: string) =>
  call<Status>(BASE, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ ssid, password }),
  });
