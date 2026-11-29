import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { aggregate, mockApi, resetStores, zone, type Route } from "../../test-utils";
import { useZoneAggregation } from "../../store/useZoneAggregation";
import { HousePage } from "./HousePage";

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

/** The Logement page, once its Home card is read. */
async function setup(
  settings: Record<string, string> = {},
  routes: Record<string, Route | Route[]> = {},
) {
  const api = mockApi({
    "GET /api/v1/settings": { body: settings },
    "GET /api/v1/settings/timezones": { body: ZONES },
    "GET /api/v1/zones": { body: [zone(ROOT, "Home")] },
    "GET /api/v1/zones/aggregation": { body: {} },
    "GET /api/v1/system/version": { body: VERSION },
    ...routes,
  });
  window.location.hash = "#/house";
  render(<HousePage />);
  await screen.findByLabelText("Latitude");
  return api;
}

const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;
const save = () => screen.queryByRole("button", { name: "Save" });

describe("HousePage (spec 073, R2)", () => {
  it("is titled Property and shows the Home card", async () => {
    await setup();
    expect(screen.getByRole("heading", { level: 1, name: "Property" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 2, name: "Name and location" })).toBeTruthy();
  });
});

describe("HousePage, Home card", () => {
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
      render(<HousePage />);
      expect(await screen.findByLabelText("Fuseau horaire")).toBeTruthy();
      expect(screen.getByText("Aujourd'hui")).toBeTruthy();
      expect(screen.getByRole("heading", { level: 1, name: "Logement" })).toBeTruthy();
    } finally {
      setLanguage("en");
    }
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
