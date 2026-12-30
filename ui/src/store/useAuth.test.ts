import { afterEach, describe, expect, it, vi } from "vitest";
import { authTokens, mockApi, resetStores, standardTokens, storeSession } from "../test-utils";
import i18n, { setLanguage } from "../i18n";
import { useAuth } from "./useAuth";

afterEach(() => {
  resetStores();
  vi.unstubAllGlobals();
});

describe("auth store", () => {
  it("a lost home is forgotten once an account is made", async () => {
    mockApi({
      "GET /api/v1/auth/status": { body: { setupRequired: true, homeLost: true } },
      "POST /api/v1/auth/setup": { status: 201, body: authTokens() },
    });
    await useAuth.getState().checkStatus();
    expect(useAuth.getState().homeLost).toBe(true);
    await useAuth
      .getState()
      .setup({ username: "a", password: "synthetic-pass-1", displayName: "A" });
    expect(useAuth.getState().homeLost).toBe(false);
  });

  it("setup required: the status says so, tokens left over are dropped", async () => {
    storeSession();
    mockApi({ "GET /api/v1/auth/status": { body: { setupRequired: true } } });
    await useAuth.getState().checkStatus();
    expect(useAuth.getState()).toMatchObject({ setupRequired: true, isAuthenticated: false });
    expect(localStorage.getItem("sowel_refresh_token")).toBeNull();
  });

  it("no stored token: the login screen state, no refresh asked", async () => {
    const api = mockApi({ "GET /api/v1/auth/status": { body: { setupRequired: false } } });
    await useAuth.getState().checkStatus();
    expect(useAuth.getState()).toMatchObject({
      setupRequired: false,
      isAuthenticated: false,
      loading: false,
    });
    expect(api.count("POST /api/v1/auth/refresh")).toBe(0);
  });

  it("a stored token: the session is restored by one refresh", async () => {
    storeSession();
    const api = mockApi({
      "GET /api/v1/auth/status": { body: { setupRequired: false } },
      "POST /api/v1/auth/refresh": { body: authTokens() },
    });
    await useAuth.getState().checkStatus();
    expect(useAuth.getState().isAuthenticated).toBe(true);
    expect(api.count("POST /api/v1/auth/refresh")).toBe(1);
  });

  it("a host that cannot be reached is not a login screen", async () => {
    vi.stubGlobal("fetch", () => Promise.reject(new TypeError("Failed to fetch")));
    await useAuth.getState().checkStatus();
    expect(useAuth.getState()).toMatchObject({ unreachable: true, isAuthenticated: false });
  });

  it("concurrent refreshes share one request", async () => {
    storeSession();
    const api = mockApi({ "POST /api/v1/auth/refresh": { body: authTokens() } });
    const [a, b] = await Promise.all([
      useAuth.getState().refreshSession(),
      useAuth.getState().refreshSession(),
    ]);
    expect([a, b]).toEqual([true, true]);
    expect(api.count("POST /api/v1/auth/refresh")).toBe(1);
  });

  it("a refresh refused with 401 clears the tokens", async () => {
    storeSession();
    useAuth.setState({ isAuthenticated: true });
    mockApi({
      "POST /api/v1/auth/refresh": { status: 401, body: { error: "Invalid refresh token" } },
    });
    expect(await useAuth.getState().refreshSession()).toBe(false);
    expect(useAuth.getState().isAuthenticated).toBe(false);
    expect(localStorage.getItem("sowel_refresh_token")).toBeNull();
  });

  it("another tab renewed first: its tokens are adopted, not cleared", async () => {
    storeSession("access-0", "refresh-0");
    const user = authTokens().user;
    useAuth.setState({ isAuthenticated: true, user });
    const api = mockApi({
      "POST /api/v1/auth/refresh": () => {
        // The other tab's answer arrived while this request was on its way.
        localStorage.setItem("sowel_access_token", "access-other");
        localStorage.setItem("sowel_refresh_token", "refresh-other");
        return { status: 401, body: { error: "Invalid refresh token" } };
      },
      "GET /api/v1/me": { body: user },
    });
    expect(await useAuth.getState().refreshSession()).toBe(true);
    expect(useAuth.getState().isAuthenticated).toBe(true);
    expect(localStorage.getItem("sowel_refresh_token")).toBe("refresh-other");
    expect(api.count("POST /api/v1/auth/refresh")).toBe(1);
    // The next request carries the adopted token.
    await useAuth.getState().fetchMe();
    expect(api.headersOf.at(-1)?.Authorization).toBe("Bearer access-other");
  });

  it("another tab renewed while this page was loading: one renewal with its token", async () => {
    storeSession("access-0", "refresh-0");
    const api = mockApi({
      "POST /api/v1/auth/refresh": [
        () => {
          localStorage.setItem("sowel_access_token", "access-other");
          localStorage.setItem("sowel_refresh_token", "refresh-other");
          return { status: 401, body: { error: "Invalid refresh token" } };
        },
        { body: authTokens("a2", "r2") },
      ],
    });
    expect(await useAuth.getState().refreshSession()).toBe(true);
    expect(useAuth.getState()).toMatchObject({ isAuthenticated: true });
    expect(useAuth.getState().user).not.toBeNull();
    expect(api.calls[1]?.body).toEqual({ refreshToken: "refresh-other" });
    expect(localStorage.getItem("sowel_refresh_token")).toBe("r2");
  });

  it("a refresh that fails on a busy host keeps the tokens", async () => {
    storeSession("access-0", "refresh-0");
    useAuth.setState({ isAuthenticated: true });
    mockApi({ "POST /api/v1/auth/refresh": { status: 503, body: { error: "Busy" } } });
    expect(await useAuth.getState().refreshSession()).toBe(false);
    expect(useAuth.getState().isAuthenticated).toBe(true);
    expect(localStorage.getItem("sowel_refresh_token")).toBe("refresh-0");
  });

  it("logout sends the token and the refresh token, then clears both", async () => {
    storeSession("access-0", "refresh-0");
    useAuth.setState({ isAuthenticated: true });
    let bearer: string | null = null;
    const fetchMock = vi.fn(async (_url: string, init?: RequestInit) => {
      bearer = new Headers(init?.headers).get("Authorization");
      return new Response(null, { status: 204 });
    });
    vi.stubGlobal("fetch", fetchMock);
    await useAuth.getState().logout();
    expect(fetchMock.mock.calls[0][0]).toBe("/api/v1/auth/logout");
    expect(JSON.parse(String(fetchMock.mock.calls[0][1]?.body))).toEqual({
      refreshToken: "refresh-0",
    });
    expect(bearer).toBe("Bearer access-0");
    expect(localStorage.getItem("sowel_access_token")).toBeNull();
    expect(useAuth.getState().isAuthenticated).toBe(false);
  });

  it("logout clears the session even when the host refuses it", async () => {
    storeSession();
    useAuth.setState({ isAuthenticated: true });
    mockApi({ "POST /api/v1/auth/logout": { status: 401 } });
    await useAuth.getState().logout();
    expect(localStorage.getItem("sowel_refresh_token")).toBeNull();
    expect(useAuth.getState().isAuthenticated).toBe(false);
  });

  it("the user comes from the login, the refresh and the password change answers (spec 077)", async () => {
    mockApi({
      "POST /api/v1/auth/login": { body: standardTokens() },
      "POST /api/v1/auth/refresh": { body: authTokens("a2", "r2") },
      "PUT /api/v1/me/password": { body: { success: true, ...authTokens("a3", "r3", "standard") } },
    });
    await useAuth.getState().login("lea", "12345678");
    expect(useAuth.getState().user).toMatchObject({ username: "lea", role: "standard" });
    storeSession("a1", "r1");
    await useAuth.getState().refreshSession();
    expect(useAuth.getState().user).toMatchObject({ username: "admin", role: "admin" });
    await useAuth.getState().changePassword("12345678", "87654321");
    expect(useAuth.getState().user?.role).toBe("standard");
    expect(localStorage.getItem("sowel_access_token")).toBe("a3");
    expect(localStorage.getItem("sowel_refresh_token")).toBe("r3");
  });

  it("fetchMe and updatePreferences replace the user with the host's answer (spec 077)", async () => {
    const lea = standardTokens().user;
    mockApi({
      "GET /api/v1/me": { body: { ...lea, displayName: "Lea M" } },
      "PUT /api/v1/me/preferences": { body: { ...lea, preferences: { language: "fr" } } },
    });
    await useAuth.getState().fetchMe();
    expect(useAuth.getState().user?.displayName).toBe("Lea M");
    await useAuth.getState().updatePreferences({ language: "fr" });
    expect(useAuth.getState().user?.preferences.language).toBe("fr");
  });
});

describe("the account's language (spec 078)", () => {
  const withLanguage = (language: "fr" | "en", role: "admin" | "standard" = "admin") => {
    const tokens = authTokens("a1", "r1", role);
    return { ...tokens, user: { ...tokens.user, preferences: { language } } };
  };

  it("login applies the account's language and stores it in solite_language", async () => {
    setLanguage("fr");
    mockApi({ "POST /api/v1/auth/login": { body: withLanguage("en") } });
    await useAuth.getState().login("admin", "12345678");
    expect(i18n.language).toBe("en");
    expect(localStorage.getItem("solite_language")).toBe("en");
  });

  it("setup applies it too", async () => {
    mockApi({ "POST /api/v1/auth/setup": { body: withLanguage("fr") } });
    await useAuth.getState().setup({ username: "admin", password: "12345678", displayName: "A" });
    expect(i18n.language).toBe("fr");
    expect(localStorage.getItem("solite_language")).toBe("fr");
  });

  it("the first refresh of a page applies it, a second one in the same page applies nothing", async () => {
    storeSession();
    mockApi({
      "POST /api/v1/auth/refresh": [{ body: withLanguage("en") }, { body: withLanguage("fr") }],
    });
    setLanguage("fr");
    await useAuth.getState().refreshSession();
    expect(i18n.language).toBe("en");
    await useAuth.getState().refreshSession();
    expect(i18n.language).toBe("en");
    expect(localStorage.getItem("solite_language")).toBe("en");
  });
});

describe("a passing refusal at page load", () => {
  it("is not a login screen while the tokens are kept, and is tried again", async () => {
    vi.useFakeTimers();
    storeSession();
    const busy = { status: 503, body: { error: "Busy" } };
    const api = mockApi({
      "GET /api/v1/auth/status": { body: { setupRequired: false } },
      "POST /api/v1/auth/refresh": [busy, busy, { body: authTokens() }],
    });
    await useAuth.getState().checkStatus();
    expect(useAuth.getState()).toMatchObject({ unreachable: true, isAuthenticated: false });
    await vi.advanceTimersByTimeAsync(2000);
    expect(useAuth.getState().unreachable).toBe(true);
    await vi.advanceTimersByTimeAsync(4000);
    expect(api.count("POST /api/v1/auth/refresh")).toBe(3);
    expect(useAuth.getState()).toMatchObject({ unreachable: false, isAuthenticated: true });
    vi.useRealTimers();
  });
});
