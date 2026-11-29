import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  aggregate,
  homeRoutes,
  mockApi,
  resetStores,
  storeSession,
  zone,
  type Route,
} from "../../test-utils";
import { useAuth } from "../../store/useAuth";
import { useUpdateEvents } from "../../store/useUpdateEvents";
import { useZoneAggregation } from "../../store/useZoneAggregation";
import { SettingsPage } from "./SettingsPage";
import { App } from "../../App";

const ROOT = "00000000-0000-0000-0000-000000000001";
const VERSION = { current: "0.1.0", latest: null, updateAvailable: false, releaseUrl: null };
const ZONES = ["UTC", "Europe/Paris", "America/New_York"];

beforeEach(() => {
  window.location.hash = "";
});

afterEach(async () => {
  vi.useRealTimers();
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  window.location.hash = "";
  await new Promise((resolve) => setTimeout(resolve, 120));
});

/** The page on its General tab (the default), or on System (`?tab=system`). */
async function setup(
  settings: Record<string, string> = {},
  routes: Record<string, Route | Route[]> = {},
  tab: "general" | "system" = "general",
) {
  const api = mockApi({
    "GET /api/v1/settings": { body: settings },
    "GET /api/v1/settings/timezones": { body: ZONES },
    "GET /api/v1/zones": { body: [zone(ROOT, "Home")] },
    "GET /api/v1/zones/aggregation": { body: {} },
    "GET /api/v1/system/version": { body: VERSION },
    ...routes,
  });
  window.location.hash = tab === "system" ? "#/settings?tab=system" : "#/settings";
  render(<SettingsPage />);
  if (tab === "general") await screen.findByLabelText("Latitude");
  else await screen.findByRole("button", { name: "Factory reset" });
  return api;
}

const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;
const save = () => screen.queryByRole("button", { name: "Save" });

describe("SettingsPage, Home card", () => {
  it("fills the fields and the time zone list, Save hidden", async () => {
    await setup({
      "home.name": "Annex",
      "home.latitude": "48.8566",
      "home.longitude": "2.3522",
      "home.timezone": "Europe/Paris",
      "home.sunriseOffset": "10",
    });
    expect(field("Home name").value).toBe("Annex");
    expect(field("Latitude").value).toBe("48.8566");
    expect(field("Longitude").value).toBe("2.3522");
    expect(field("Sunrise offset (min)").value).toBe("10");
    expect(field("Sunset offset (min)").value).toBe("45");
    const select = screen.getByLabelText("Timezone") as HTMLSelectElement;
    expect(select.value).toBe("Europe/Paris");
    expect([...select.options].map((o) => o.value)).toEqual(ZONES);
    expect(save()).toBeNull();
  });

  it("shows UTC when the time zone is unset, and saves the six keys with a comma turned to a dot", async () => {
    const api = await setup({}, { "PUT /api/v1/settings": { body: { success: true } } });
    expect((screen.getByLabelText("Timezone") as HTMLSelectElement).value).toBe("UTC");
    fireEvent.input(field("Latitude"), { target: { value: "48,8566" } });
    expect(field("Latitude").value).toBe("48.8566");
    fireEvent.change(screen.getByLabelText("Timezone"), { target: { value: "Europe/Paris" } });
    fireEvent.click(save()!);
    // The button reads "Saving..." while the GET then the PUT (saveSettings) run.
    await waitFor(() => expect(api.count("PUT /api/v1/settings")).toBe(1));
    await waitFor(() => expect(save()).toBeNull());
    expect(api.calls.find((c) => c.key === "PUT /api/v1/settings")!.body).toEqual({
      "home.name": "",
      "home.latitude": "48.8566",
      "home.longitude": "",
      "home.sunriseOffset": "30",
      "home.sunsetOffset": "45",
      "home.timezone": "Europe/Paris",
    });
  });

  it("reads the home settings and the time zone again after a successful save, for the top bar", async () => {
    const api = await setup(
      {},
      {
        "PUT /api/v1/settings": { body: { success: true } },
        "GET /api/v1/system/timezone": {
          body: { tz: "Europe/Paris", source: "env", offsetHours: 1 },
        },
      },
    );
    expect(api.count("GET /api/v1/system/timezone")).toBe(0);
    const settingsReads = api.count("GET /api/v1/settings"); // the cards' own reads
    fireEvent.input(field("Home name"), { target: { value: "Annex" } });
    fireEvent.click(save()!);
    await waitFor(() => expect(save()).toBeNull());
    await waitFor(() => expect(api.count("GET /api/v1/system/timezone")).toBe(1));
    // saveSettings' read just before the PUT (spec 040, R4.10), and the top bar's read after it.
    expect(api.count("GET /api/v1/settings")).toBe(settingsReads + 2);
  });

  it("shows the host's text when the PUT is refused, Save stays", async () => {
    await setup(
      {},
      {
        "PUT /api/v1/settings": { status: 400, body: { error: "Invalid value for home.latitude" } },
      },
    );
    fireEvent.input(field("Latitude"), { target: { value: "99x" } });
    fireEvent.click(save()!);
    expect(await screen.findByText("Invalid value for home.latitude")).toBeTruthy();
    expect(save()).toBeTruthy();
  });

  it("shows today's sun times and Day from the root aggregation, the hint when there are none", async () => {
    await setup();
    expect(screen.getByText("Set the location to get the sun times")).toBeTruthy();
    act(() => {
      useZoneAggregation.setState({
        data: { [ROOT]: aggregate({ sunrise: "05:46", sunset: "21:57", isDaylight: true }) },
      });
    });
    expect(screen.getByText("Sunrise 05:46, sunset 21:57, day")).toBeTruthy();
    act(() => {
      useZoneAggregation.setState({
        data: { [ROOT]: aggregate({ sunrise: "--:--", sunset: "--:--", isDaylight: false }) },
      });
    });
    expect(screen.getByText("Sunrise --:--, sunset --:--, night")).toBeTruthy();
  });

  it("speaks French in a French browser", async () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("fr-FR");
    const { setLanguage, detectLanguage } = await import("../../i18n");
    setLanguage(detectLanguage());
    try {
      mockApi({
        "GET /api/v1/settings": { body: {} },
        "GET /api/v1/settings/timezones": { body: ZONES },
      });
      render(<SettingsPage />);
      expect(await screen.findByLabelText("Fuseau horaire")).toBeTruthy();
      expect(screen.getByText("Aujourd'hui")).toBeTruthy();
      expect(screen.getByRole("tab", { name: "Général" })).toBeTruthy();
      expect(screen.getByRole("tab", { name: "Système" })).toBeTruthy();
    } finally {
      setLanguage("en");
    }
  });
});

describe("Settings in the navigation", () => {
  it("has its entry in Administration, and #/settings shows the page", async () => {
    mockApi({
      ...homeRoutes({ zones: [zone(ROOT, "Home")] }),
      "GET /api/v1/settings": { body: {} },
      "GET /api/v1/settings/timezones": { body: ZONES },
    });
    window.location.hash = "#/settings";
    storeSession();
    render(<App />);
    expect(await screen.findByRole("heading", { level: 1, name: "Settings" })).toBeTruthy();
    const link = screen.getAllByRole("link", { name: "Settings" })[0];
    expect(link.getAttribute("href")).toBe("#/settings");
    expect(link.getAttribute("aria-current")).toBeTruthy();
  });

  it("keeps Settings marked in the sidebar on #/settings?tab=system", async () => {
    mockApi({
      ...homeRoutes({ zones: [zone(ROOT, "Home")] }),
      "GET /api/v1/settings": { body: {} },
      "GET /api/v1/settings/timezones": { body: ZONES },
    });
    window.location.hash = "#/settings?tab=system";
    storeSession();
    render(<App />);
    expect(await screen.findByRole("tab", { name: "System" })).toBeTruthy();
    const link = screen.getAllByRole("link", { name: "Settings" })[0];
    expect(link.getAttribute("aria-current")).toBeTruthy();
  });
});

describe("SettingsPage, Restart and reset card, Factory reset", () => {
  const open = () => fireEvent.click(screen.getByRole("button", { name: "Factory reset" }));
  const RESET = "POST /api/v1/system/factory-reset";

  it("asks for a confirmation first, and Cancel sends nothing", async () => {
    const api = await setup({}, {}, "system");
    open();
    const dialog = screen.getByRole("dialog", { name: "Erase everything?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.count(RESET)).toBe(0);
  });

  it("success: sends {} as JSON, clears the tokens and shows the first-start state", async () => {
    storeSession();
    useAuth.setState({ isAuthenticated: true, loading: false, setupRequired: false });
    const api = await setup({}, { [RESET]: { status: 204 } }, "system");
    open();
    fireEvent.click(screen.getByRole("button", { name: "Erase everything" }));
    await waitFor(() => expect(useAuth.getState().setupRequired).toBe(true));
    expect(api.calls.find((c) => c.key === RESET)!.body).toEqual({});
    expect(useAuth.getState().isAuthenticated).toBe(false);
    expect(localStorage.getItem("sowel_refresh_token")).toBeNull();
  });

  it("refusal: shows the host's text and keeps the session", async () => {
    storeSession();
    useAuth.setState({ isAuthenticated: true, loading: false, setupRequired: false });
    await setup(
      {},
      {
        [RESET]: {
          status: 403,
          body: { error: "Press the button on the box, then try again", confirmRequired: true },
        },
      },
      "system",
    );
    open();
    fireEvent.click(screen.getByRole("button", { name: "Erase everything" }));
    expect(await screen.findByText("Press the button on the box, then try again")).toBeTruthy();
    expect(useAuth.getState().isAuthenticated).toBe(true);
    expect(localStorage.getItem("sowel_refresh_token")).toBe("refresh-0");
  });
});

describe("SettingsPage, Updates card (spec 068, R3)", () => {
  const SUP = "POST /api/v1/system/update";
  const sup = () => new File(["SUP"], "solite.sup");
  const choose = (file: File) =>
    fireEvent.change(screen.getByLabelText("Update file"), { target: { files: [file] } });
  const install = () => screen.getByRole("button", { name: /^Install/ }) as HTMLButtonElement;
  const button = (name: string | RegExp) =>
    screen.getByRole("button", { name }) as HTMLButtonElement;
  const open = (routes: Record<string, Route | Route[]> = {}, settings = {}) =>
    setup(settings, routes, "system");

  it("has no version line and no polling of its own: the badge and the overlay say them", async () => {
    const api = await open();
    expect(screen.queryByText(/Running version/)).toBeNull();
    expect(screen.queryByText("No check since the box started")).toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(api.count("GET /api/v1/system/version")).toBeLessThanOrEqual(2);
  });

  it("keeps Install disabled until a file is chosen", async () => {
    await open();
    expect(install().disabled).toBe(true);
    choose(sup());
    await waitFor(() => expect(install().disabled).toBe(false));
  });

  it("posts the file as octet-stream with the token and sets the overlay's state", async () => {
    storeSession();
    const api = await open({ [SUP]: { body: { message: "Installed 0.2.0, restarting" } } });
    choose(sup());
    fireEvent.click(install());
    await waitFor(() => expect(useUpdateEvents.getState().inProgress).toBe(true));
    await waitFor(() => expect(api.count(SUP)).toBe(1));
    const at = api.calls.findIndex((c) => c.key === SUP);
    expect(api.headersOf[at]!["Content-Type"]).toBe("application/octet-stream");
    expect(api.headersOf[at]!["Authorization"]).toMatch(/^Bearer /);
    expect(api.calls[at]!.body).toBeInstanceOf(File);
  });

  it("opens the overlay at the start of the upload, closes it on a 413 and shows the server's text", async () => {
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    await open({
      [SUP]: async () => {
        await gate;
        return { status: 413, body: { error: "Update file too large" } };
      },
    });
    choose(sup());
    fireEvent.click(install());
    const busy = await screen.findByRole("button", { name: "Installing…" });
    expect((busy as HTMLButtonElement).disabled).toBe(true);
    expect(useUpdateEvents.getState().inProgress).toBe(true);
    release();
    expect(await screen.findByText("Update file too large")).toBeTruthy();
    expect(useUpdateEvents.getState().inProgress).toBe(false);
    expect(install().disabled).toBe(false);
  });

  it("keeps the overlay when the upload loses its connection: the box may be restarting", async () => {
    await open({
      [SUP]: async () => {
        throw new TypeError("Failed to fetch");
      },
    });
    choose(sup());
    fireEvent.click(install());
    await waitFor(() => expect(install().disabled).toBe(false));
    expect(useUpdateEvents.getState().inProgress).toBe(true);
  });

  it("shows the error text of a refused file", async () => {
    await open({ [SUP]: { status: 400, body: { error: "Bad signature" } } });
    choose(sup());
    fireEvent.click(install());
    expect(await screen.findByText("Bad signature")).toBeTruthy();
    expect(useUpdateEvents.getState().inProgress).toBe(false);
  });

  it("toggles the automatic check: the whole map is sent with update.autoCheck", async () => {
    const api = await open(
      { "PUT /api/v1/settings": { body: { success: true } } },
      { "home.name": "Annex", "update.manifestUrl": "http://x.test/m.json" },
    );
    const box_ = screen.getByLabelText("Check for a new version once a day") as HTMLInputElement;
    expect(box_.checked).toBe(false);
    fireEvent.click(box_);
    await waitFor(() => expect(api.count("PUT /api/v1/settings")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/settings")!.body).toEqual({
      "home.name": "Annex",
      "update.manifestUrl": "http://x.test/m.json",
      "update.autoCheck": "true",
    });
    await waitFor(() => expect(box_.checked).toBe(true));
  });

  it("saves the manifest's address with the whole map; an empty one returns to the default", async () => {
    const api = await open(
      { "PUT /api/v1/settings": { body: { success: true } } },
      { "home.name": "Annex", "update.autoCheck": "true" },
    );
    fireEvent.input(screen.getByLabelText("Manifest address"), {
      target: { value: "http://127.0.0.1:9/manifest.json" },
    });
    fireEvent.click(button("Save the manifest address"));
    await waitFor(() => expect(api.count("PUT /api/v1/settings")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/settings")!.body).toEqual({
      "home.name": "Annex",
      "update.autoCheck": "true",
      "update.manifestUrl": "http://127.0.0.1:9/manifest.json",
    });
  });

  it("shows the server's text when the manifest's address is refused", async () => {
    await open({
      "PUT /api/v1/settings": {
        status: 400,
        body: { error: "Invalid value for update.manifestUrl" },
      },
    });
    fireEvent.input(screen.getByLabelText("Manifest address"), { target: { value: "nope" } });
    fireEvent.click(button("Save the manifest address"));
    expect(await screen.findByText("Invalid value for update.manifestUrl")).toBeTruthy();
  });

  it("the Home card keeps the update.* keys it did not touch", async () => {
    const api = await setup(
      { "update.autoCheck": "true", "update.manifestUrl": "http://x.test/m.json" },
      { "PUT /api/v1/settings": { body: { success: true } } },
    );
    fireEvent.input(field("Home name"), { target: { value: "Annex" } });
    fireEvent.click(save()!);
    await waitFor(() => expect(api.count("PUT /api/v1/settings")).toBe(1));
    const body = api.calls.find((c) => c.key === "PUT /api/v1/settings")!.body as Record<
      string,
      string
    >;
    expect(body["update.autoCheck"]).toBe("true");
    expect(body["update.manifestUrl"]).toBe("http://x.test/m.json");
    expect(body["home.name"]).toBe("Annex");
  });
});
