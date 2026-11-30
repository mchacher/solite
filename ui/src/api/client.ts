// Ported from Sowel ui/src/api/client.ts (Sowel commit 5da84dc1, UI 1.87.0): the access token, its
// refresh on 401 (spec 029, R9.4) and `fetchPublic`. Added: a GET answered 503 is retried once after
// 1 s, as a 429 is (spec 014, R9.6); `fetchSession` (the token, no refresh: logout); a 403 with
// `setupRequired` calls the handler the auth store sets (the home was reset: first-start screen).

export const API_BASE = "/api/v1";

// Token state, set by the auth store.
let accessToken: string | null = null;
let onUnauthorized: (() => Promise<boolean>) | null = null;
let onSetupRequired: (() => void) | null = null;

export function setAccessToken(token: string | null): void {
  accessToken = token;
}

/** The handler returns true when the session was refreshed (the request is then repeated once). */
export function setOnUnauthorized(handler: () => Promise<boolean>): void {
  onUnauthorized = handler;
}

/**
 * While the box is attached to Sowel (spec 064, D91) the interface reads only: the store of the
 * link sets this. The API itself still takes the admin's writes; the rule is the interface's.
 */
let readOnly = false;

export function setReadOnly(value: boolean): void {
  readOnly = value;
}

/**
 * What an attached box's interface may still send: orders (an equipment's and a zone's, spec 075),
 * recipe actions, session, the person's own account (`/me`, spec 077: not the home's configuration),
 * detach, updates. The dashboard's widget writes are not in the list:
 * attached, the page reads only.
 */
const WRITABLE_WHILE_ATTACHED = [
  /^\/api\/v1\/auth\//,
  /^\/api\/v1\/equipments\/[^/?]+\/orders\/[^/?]+$/,
  /^\/api\/v1\/zones\/[^/?]+\/orders\/[^/?]+$/,
  /^\/api\/v1\/recipe-instances\/[^/?]+\/actions$/,
  /^\/api\/v1\/me(\/preferences|\/password)?$/,
  /^\/api\/v1\/system\/sowel$/,
  /^\/api\/v1\/system\/(update|restart|version\/check)$/,
];

export function setOnSetupRequired(handler: () => void): void {
  onSetupRequired = handler;
}

/** The access token, for the live connection's subprotocol. */
export function getAccessToken(): string | null {
  return accessToken;
}

/**
 * An HTTP failure with its status code, so a caller can tell a busy server (429) from a
 * missing record (404) or a dropped connection (0). The message is the server's own text,
 * exactly as the plain `Error` used to carry it, so callers that read `err.message` keep
 * working.
 *
 * Issue #1141 — `fromServer` is false when the client wrote the message itself (« Session
 * expired », `HTTP 403: Forbidden` when the body carried no `error`): that text is English
 * and not meant for the user, so `apiErrorMessage` translates by status instead.
 */
export class ApiError extends Error {
  readonly status: number;
  readonly fromServer: boolean;

  constructor(
    status: number,
    message: string,
    options?: { cause?: unknown; fromServer?: boolean },
  ) {
    super(message, options);
    this.name = "ApiError";
    this.status = status;
    this.fromServer = options?.fromServer ?? true;
  }
}

/** The refusal of a write while attached; the text shown is the interface's own (`attached.readOnly`). */
export class AttachedError extends ApiError {
  constructor() {
    super(403, "This box is attached to Sowel: change it there, or detach it first", {
      fromServer: false,
    });
    this.name = "AttachedError";
  }
}

/** `fetch` itself rejects when the request never got an answer (offline, DNS, reset). */
async function send(url: string, init: RequestInit): Promise<Response> {
  try {
    return await fetch(url, init);
  } catch (err) {
    // An abort is the caller's own decision, not a network failure.
    if (err instanceof Error && err.name === "AbortError") throw err;
    throw new ApiError(0, err instanceof Error ? err.message : String(err), { cause: err });
  }
}

async function failure(response: Response): Promise<ApiError> {
  const body = await response.json().catch(() => ({}));
  const serverText = (body as { error?: unknown }).error;
  if (typeof serverText === "string" && serverText) {
    return new ApiError(response.status, serverText);
  }
  return new ApiError(response.status, `HTTP ${response.status}: ${response.statusText}`, {
    fromServer: false,
  });
}

/**
 * The two texts of the box's gate for a token it refuses (`Authentication required`, `Invalid or
 * expired token`). Any other 401 (a wrong current password on `PUT /me/password`) is the route's
 * own answer: a refresh and a repeat would only hash a second time and rotate the tokens.
 */
const GATE_401_TEXTS = ["Invalid or expired token", "Authentication required"];

async function isGateRefusal(response: Response): Promise<boolean> {
  const body = await response
    .clone()
    .json()
    .catch(() => ({}));
  const text = (body as { error?: unknown }).error;
  return typeof text !== "string" || GATE_401_TEXTS.includes(text);
}

/** A burst can 429 a legitimate read, and the box answers 503 when its workers are all busy. */
const RATE_LIMIT_MAX_WAIT_MS = 5000;

function parseRetryAfter(header: string | null): number {
  const seconds = Number(header);
  if (!Number.isFinite(seconds) || seconds <= 0) return 1000;
  return Math.min(seconds * 1000, RATE_LIMIT_MAX_WAIT_MS);
}

interface Mode {
  /** Send the access token. */
  token: boolean;
  /** Ask for a refresh on a 401 and repeat the request once. */
  refresh: boolean;
  /** Read a successful answer as a file (the backup's download) instead of JSON. */
  blob?: boolean;
}

async function request<T>(
  url: string,
  options: RequestInit | undefined,
  mode: Mode,
  retried = false,
  repeated = false,
): Promise<T> {
  const asked = (options?.method ?? "GET").toUpperCase();
  if (
    readOnly &&
    mode.token &&
    asked !== "GET" &&
    asked !== "HEAD" &&
    !WRITABLE_WHILE_ATTACHED.some((allowed) => allowed.test(url))
  ) {
    throw new AttachedError();
  }
  const headers: Record<string, string> = {};
  const used = mode.token ? accessToken : null;
  if (used) headers["Authorization"] = `Bearer ${used}`;
  // The box refuses a POST or PUT whose Content-Type is not JSON (a guard against requests from another
  // site), body or not: enable, disable and the other bodiless POSTs carry the type too.
  if (options?.body || asked === "POST" || asked === "PUT") {
    headers["Content-Type"] = "application/json";
  }

  // The caller's own headers (an upload's Content-Type) are added to the token's, not instead of it.
  const response = await send(url, {
    ...options,
    headers: { ...headers, ...(options?.headers as Record<string, string> | undefined) },
  });

  // Rate limited (429) or busy (503): retry reads once after the advertised delay (1 s when none).
  // Only GETs are retried — replaying a mutation blindly could apply it twice.
  const method = (options?.method ?? "GET").toUpperCase();
  if ((response.status === 429 || response.status === 503) && !retried && method === "GET") {
    await new Promise((resolve) =>
      setTimeout(resolve, parseRetryAfter(response.headers.get("retry-after"))),
    );
    return request<T>(url, options, mode, true, repeated);
  }

  if (
    response.status === 401 &&
    mode.refresh &&
    onUnauthorized &&
    !repeated &&
    (await isGateRefusal(response))
  ) {
    // Another request may have refreshed the token while this one was on its way.
    const success = accessToken !== used && accessToken !== null ? true : await onUnauthorized();
    if (success) return request<T>(url, options, mode, retried, true);
    throw new ApiError(401, "Session expired", { fromServer: false });
  }

  if (response.status === 403 && mode.token && onSetupRequired) {
    const body = await response
      .clone()
      .json()
      .catch(() => ({}));
    if ((body as { setupRequired?: unknown }).setupRequired === true) onSetupRequired();
  }

  if (!response.ok) throw await failure(response);

  if (response.status === 204) return undefined as T;
  if (mode.blob) return response.blob() as Promise<T>;
  return response.json() as Promise<T>;
}

/** An authenticated request: the token, refreshed on a 401. */
export function fetchJSON<T>(url: string, options?: RequestInit): Promise<T> {
  return request<T>(url, options, { token: true, refresh: true });
}

/** An authenticated download (spec 035): the token and its refresh, the answer as a `Blob`. */
export function fetchBlob(url: string, options?: RequestInit): Promise<Blob> {
  return request<Blob>(url, options, { token: true, refresh: true, blob: true });
}

/** A request without a token (status, setup, login, refresh). */
export function fetchPublic<T>(url: string, options?: RequestInit): Promise<T> {
  return request<T>(url, options, { token: false, refresh: false });
}

/** The token, but no refresh: logout, which a refused session must not retry. */
export function fetchSession<T>(url: string, options?: RequestInit): Promise<T> {
  return request<T>(url, options, { token: true, refresh: false });
}
