import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  asStandardUser,
  authTokens,
  mockApi,
  resetStores,
  standardTokens,
  storeSession,
} from "../test-utils";
import { useAuth } from "../store/useAuth";
import { initialAccountTab, legacySettingsTarget, tabFromHash } from "../lib/settings-tab";
import { SettingsPage } from "./SettingsPage";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
  window.location.hash = "";
});

describe("SettingsPage, My account (spec 077, R6)", () => {
  it("shows two tabs, Profile and Security, and no Notifications", () => {
    asStandardUser();
    render(<SettingsPage />);
    expect(screen.getAllByRole("tab").map((t) => t.textContent)).toEqual(["Profile", "Security"]);
    expect(screen.getByRole("heading", { level: 1, name: "My account" })).toBeTruthy();
    // The username and the role are read only, the display name is editable.
    expect(screen.getByText("lea")).toBeTruthy();
    expect(screen.getByText("standard")).toBeTruthy();
    expect((screen.getByLabelText("Display name") as HTMLInputElement).value).toBe("Lea");
  });

  it("edits the display name: Save appears when it changed, sends PUT /me and reads the account again", async () => {
    asStandardUser();
    const api = mockApi({
      "PUT /api/v1/me": { body: { ...standardTokens().user, displayName: "Lea M" } },
      "GET /api/v1/me": { body: { ...standardTokens().user, displayName: "Lea M" } },
    });
    render(<SettingsPage />);
    expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
    fireEvent.input(screen.getByLabelText("Display name"), { target: { value: "Lea M" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.count("PUT /api/v1/me")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/me")?.body).toEqual({
      displayName: "Lea M",
    });
    await waitFor(() => expect(useAuth.getState().user?.displayName).toBe("Lea M"));
  });

  async function openPassword() {
    fireEvent.click(screen.getByRole("tab", { name: "Security" }));
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    return {
      current: screen.getByLabelText("Current password"),
      next: screen.getByLabelText("New password"),
      confirm: screen.getByLabelText("Confirm new password"),
    };
  }

  it("password: a mismatch and 7 characters are refused with Sowel's texts, nothing is sent", async () => {
    asStandardUser();
    const api = mockApi({});
    render(<SettingsPage />);
    const f = await openPassword();
    fireEvent.input(f.current, { target: { value: "old-password" } });
    fireEvent.input(f.next, { target: { value: "newpass1" } });
    fireEvent.input(f.confirm, { target: { value: "newpass2" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Passwords do not match")).toBeTruthy();
    fireEvent.input(f.next, { target: { value: "1234567" } });
    fireEvent.input(f.confirm, { target: { value: "1234567" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Password must be at least 8 characters")).toBeTruthy();
    expect(api.calls).toEqual([]);
  });

  it("password: the host's refusal is shown", async () => {
    asStandardUser();
    storeSession();
    mockApi({
      "PUT /api/v1/me/password": { status: 401, body: { error: "Current password is incorrect" } },
      // A 401 asks for a refresh and repeats the request once (the client's rule, Sowel's).
      "POST /api/v1/auth/refresh": { body: authTokens("a2", "r2", "standard") },
    });
    render(<SettingsPage />);
    const f = await openPassword();
    fireEvent.input(f.current, { target: { value: "wrong-pass" } });
    fireEvent.input(f.next, { target: { value: "12345678" } });
    fireEvent.input(f.confirm, { target: { value: "12345678" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Current password is incorrect")).toBeTruthy();
  });

  it("password: a good change sends both passwords and stores the fresh session's tokens", async () => {
    asStandardUser();
    const api = mockApi({
      "PUT /api/v1/me/password": {
        body: { success: true, ...authTokens("new-a", "new-r", "standard") },
      },
    });
    render(<SettingsPage />);
    const f = await openPassword();
    fireEvent.input(f.current, { target: { value: "old-password" } });
    fireEvent.input(f.next, { target: { value: "12345678" } });
    fireEvent.input(f.confirm, { target: { value: "12345678" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Password changed successfully")).toBeTruthy();
    expect(api.calls.find((c) => c.key === "PUT /api/v1/me/password")?.body).toEqual({
      currentPassword: "old-password",
      newPassword: "12345678",
    });
    expect(localStorage.getItem("sowel_access_token")).toBe("new-a");
    expect(localStorage.getItem("sowel_refresh_token")).toBe("new-r");
  });

  it("opens on the tab ?tab= names, and sends an administrator's old link on", () => {
    asStandardUser();
    render(<SettingsPage hash="#/settings?tab=security" />);
    expect(screen.getByRole("tab", { name: "Security" }).getAttribute("aria-selected")).toBe(
      "true",
    );
    cleanup();
    render(<SettingsPage hash="#/settings?tab=general" />);
    // A standard user stays on My account, on Profile.
    expect(screen.getByRole("tab", { name: "Profile" }).getAttribute("aria-selected")).toBe("true");
    cleanup();
    useAuth.setState({ user: authTokens().user });
    render(<SettingsPage hash="#/settings?tab=admin" />);
    expect(window.location.hash).toBe("#/users");
    expect(screen.queryByRole("tab")).toBeNull();
  });
});

describe("settings-tab (Sowel's lib)", () => {
  it("reads ?tab= from a hash address and falls back to Profile", () => {
    expect(tabFromHash("#/settings?tab=security")).toBe("security");
    expect(tabFromHash("#/settings")).toBeNull();
    expect(initialAccountTab("security")).toBe("security");
    expect(initialAccountTab("notifications")).toBe("profile");
    expect(initialAccountTab(null)).toBe("profile");
  });

  it("sends an old administrator tab to its page, a standard user's never", () => {
    expect(legacySettingsTarget("general", true)).toBe("#/house");
    expect(legacySettingsTarget("system", true)).toBe("#/version");
    expect(legacySettingsTarget("admin", true)).toBe("#/users");
    expect(legacySettingsTarget("energy", true)).toBeNull();
    expect(legacySettingsTarget("profile", true)).toBeNull();
    expect(legacySettingsTarget(null, true)).toBeNull();
    for (const tab of ["general", "system", "admin"]) {
      expect(legacySettingsTarget(tab, false)).toBeNull();
    }
  });
});

describe("SettingsPage, the Preferences card (spec 078)", () => {
  const lea = () => standardTokens().user;

  it("shows two language buttons and three theme buttons, the current ones marked", () => {
    asStandardUser();
    localStorage.setItem("sowel_theme", "dark");
    render(<SettingsPage />);
    expect(screen.getByRole("heading", { name: "Preferences" })).toBeTruthy();
    const marked = (name: string) =>
      screen.getByRole("button", { name }).className.includes("bg-primary-fill");
    expect(["English", "Français"].map(marked)).toEqual([true, false]);
    expect(["Light", "System", "Dark"].map(marked)).toEqual([false, false, true]);
  });

  it("Français: the page is in French at once and PUT /me/preferences carries the language", async () => {
    asStandardUser();
    const api = mockApi({
      "PUT /api/v1/me/preferences": { body: { ...lea(), preferences: { language: "fr" } } },
    });
    render(<SettingsPage />);
    fireEvent.click(screen.getByRole("button", { name: "Français" }));
    expect(screen.getByRole("heading", { level: 1, name: "Mon compte" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Préférences" })).toBeTruthy();
    await waitFor(() => expect(api.count("PUT /api/v1/me/preferences")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/me/preferences")?.body).toEqual({
      preferences: { language: "fr" },
    });
    expect(localStorage.getItem("solite_language")).toBe("fr");
  });

  it("Dark: data-theme is dark, sowel_theme is dark, the theme is sent with the preferences", async () => {
    asStandardUser();
    const api = mockApi({
      "PUT /api/v1/me/preferences": { body: { ...lea(), preferences: { language: "en" } } },
    });
    render(<SettingsPage />);
    fireEvent.click(screen.getByRole("button", { name: "Dark" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(localStorage.getItem("sowel_theme")).toBe("dark");
    await waitFor(() => expect(api.count("PUT /api/v1/me/preferences")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/me/preferences")?.body).toEqual({
      preferences: { language: "en", theme: "dark" },
    });
    document.documentElement.dataset.theme = "hybrid";
  });

  it("a theme click before the language request answers sends the language on screen", async () => {
    asStandardUser();
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    const api = mockApi({
      "PUT /api/v1/me/preferences": async () => {
        await gate;
        return { body: { ...lea(), preferences: { language: "fr" } } };
      },
    });
    render(<SettingsPage />);
    fireEvent.click(screen.getByRole("button", { name: "Français" }));
    fireEvent.click(screen.getByRole("button", { name: "Sombre" }));
    await waitFor(() => expect(api.count("PUT /api/v1/me/preferences")).toBe(2));
    expect(api.calls[1]?.body).toEqual({ preferences: { language: "fr", theme: "dark" } });
    release();
    document.documentElement.dataset.theme = "hybrid";
  });

  it("a failed request shows nothing and the language stays", async () => {
    asStandardUser();
    const api = mockApi({ "PUT /api/v1/me/preferences": { status: 500, body: { error: "x" } } });
    render(<SettingsPage />);
    fireEvent.click(screen.getByRole("button", { name: "Français" }));
    await waitFor(() => expect(api.count("PUT /api/v1/me/preferences")).toBe(1));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(screen.getByRole("heading", { level: 1, name: "Mon compte" })).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(localStorage.getItem("solite_language")).toBe("fr");
  });
});
