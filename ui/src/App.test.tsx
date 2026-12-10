import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { setLanguage } from "./i18n";
import { usePairing } from "./store/usePairing";
import { useSupervisor } from "./store/useSupervisor";
import {
  FakeWebSocket,
  openSocket,
  storeSession,
  aggregate,
  authTokens,
  device,
  deviceWithData,
  homeRoutes,
  installFakeWebSocket,
  light,
  mockApi,
  resetStores,
  sensor,
  standardTokens,
  zone,
  type Route,
} from "./test-utils";

beforeEach(() => {
  installFakeWebSocket();
  window.location.hash = "";
});

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

// Root > Garage > Workshop, Root > House.
const tree = () => [
  zone("root", "Home", [
    zone("garage", "Garage", [zone("workshop", "Workshop", [], "garage")], "root"),
    zone("house", "House", [], "root"),
  ]),
];

const nav = () => screen.getByRole("navigation");

async function boot(home: Parameters<typeof homeRoutes>[0], extra: Record<string, Route> = {}) {
  const api = mockApi({ ...homeRoutes(home), ...extra });
  storeSession();
  render(<App />);
  await openSocket();
  await waitFor(() => expect(api.count("GET /api/v1/zones")).toBe(1));
  return api;
}

/** The home as a standard user sees it: the host's refresh answers a `standard` user. */
async function bootStandard() {
  return boot(
    { zones: tree(), equipments: [light("l", "House light", "house", false)] },
    { "POST /api/v1/auth/refresh": { body: standardTokens() } },
  );
}

describe("App", () => {
  it("shows the zones as a tree, indented by depth, and the first zone with equipments", async () => {
    window.location.hash = "#/zone/garage";
    await boot({
      zones: tree(),
      equipments: [
        sensor("s", "Garage climate", "garage"),
        light("l", "Garage light", "garage", true),
      ],
    });
    expect(await screen.findByRole("heading", { level: 1, name: "Garage" })).toBeTruthy();
    // The zone tree's links, not the equipment names (links to their pages) of the room.
    const links = within(nav())
      .getAllByRole("link")
      .filter((l) => (l.getAttribute("href") ?? "").startsWith("#/zone/"));
    expect(links.map((l) => l.textContent)).toEqual(["Home", "Garage", "Workshop", "House"]);
    const padding = (name: string) =>
      (within(nav()).getByText(name).closest("a")!.parentElement as HTMLElement).style.paddingLeft;
    expect(padding("Garage")).toBe("20px");
    expect(padding("Workshop")).toBe("32px");
    expect(within(nav()).getByText("Garage").closest("a")!.getAttribute("aria-current")).toBe(
      "page",
    );
    expect(screen.getByText("Garage light")).toBeTruthy();
  });

  it("shows Sowel's not-found card, not another zone, for a zone id that is gone", async () => {
    window.location.hash = "#/zone/nowhere";
    await boot(
      { zones: tree(), equipments: [light("l", "House light", "house", false)] },
      { "GET /api/v1/dashboard/widgets": { body: [] } },
    );
    expect(await screen.findByText("Zone not found")).toBeTruthy();
    expect(screen.getByText("This zone may have been deleted.")).toBeTruthy();
    expect(screen.queryByText("House light")).toBeNull();
    // The way out is a link to the home page: the dashboard (spec 075).
    fireEvent.click(screen.getByRole("link", { name: "Back to Home" }));
    expect(await screen.findByText("No widgets configured")).toBeTruthy();
    expect(screen.queryByText("Zone not found")).toBeNull();
  });

  it("does not say the zone is gone when the zones could not be read", async () => {
    window.location.hash = "#/zone/garage";
    const api = mockApi({
      ...homeRoutes({ zones: [], equipments: [] }),
      // A 500, not a 503: the client reads a 503 again after 1 s, and that second read would land in the next test.
      "GET /api/v1/zones": { status: 500, body: { error: "Unavailable" } },
    });
    storeSession();
    render(<App />);
    await openSocket();
    await waitFor(() => expect(api.count("GET /api/v1/zones")).toBeGreaterThan(0));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.queryByText("Zone not found")).toBeNull();
  });

  it("shows a centred spinner while the zones are read, then the zone", async () => {
    window.location.hash = "#/zone/house";
    let answer: () => void = () => {};
    const pending = new Promise<void>((resolve) => (answer = resolve));
    const routes = homeRoutes({
      zones: tree(),
      equipments: [light("l", "House light", "house", false)],
    });
    const zonesAnswer = routes["GET /api/v1/zones"] as { body: unknown };
    mockApi({
      ...routes,
      "GET /api/v1/zones": async () => {
        await pending;
        return zonesAnswer;
      },
    });
    storeSession();
    render(<App />);
    expect(await screen.findByRole("status", { name: "Loading..." })).toBeTruthy();
    expect(screen.queryByText("Zone not found")).toBeNull();
    answer();
    await openSocket();
    expect(await screen.findByRole("heading", { level: 1, name: "House" })).toBeTruthy();
  });

  it("says that a zone has no equipment", async () => {
    window.location.hash = "#/zone/workshop";
    await boot({ zones: tree(), equipments: [light("l", "Garage light", "garage", false)] });
    expect(await screen.findByRole("heading", { level: 1, name: "Workshop" })).toBeTruthy();
    expect(screen.getByText("No equipments")).toBeTruthy();
    expect(
      screen.getByText(
        "Workshop has no equipments yet. Add equipments in Administration > Equipments.",
      ),
    ).toBeTruthy();
  });

  it("selects the root and says there is no room yet when there is only the root zone", async () => {
    window.location.hash = "#/zone/root";
    await boot({ zones: [zone("root", "Home")] });
    // Sowel's empty state, with a link to the Topology page.
    expect(await screen.findByText("Welcome to Home")).toBeTruthy();
    expect(screen.getByRole("link", { name: "Open the Topology page" }).getAttribute("href")).toBe(
      "#/zones",
    );
    expect(within(nav()).getByText("Home").closest("a")!.getAttribute("aria-current")).toBe("page");
  });

  it("shows the root's equipments, not 'No room yet', when only the root exists", async () => {
    window.location.hash = "#/zone/root";
    await boot({
      zones: [zone("root", "Home")],
      equipments: [light("l", "Root light", "root", false)],
    });
    expect(await screen.findByText("Root light")).toBeTruthy();
    expect(screen.queryByText("Welcome to Home")).toBeNull();
  });

  it("says there is no room when the API has no zone at all", async () => {
    window.location.hash = "#/zone/%";
    await boot({ zones: [] });
    expect(await screen.findByText("Welcome to Home")).toBeTruthy();
  });

  it("sets the hash when a zone is clicked and follows hashchange", async () => {
    window.location.hash = "#/zone/garage";
    await boot({
      zones: tree(),
      equipments: [
        light("l", "Garage light", "garage", false),
        light("h", "House light", "house", false),
      ],
    });
    await screen.findByRole("heading", { level: 1, name: "Garage" });
    fireEvent.click(within(nav()).getByText("House"));
    expect(window.location.hash).toBe("#/zone/house");
    expect(await screen.findByRole("heading", { level: 1, name: "House" })).toBeTruthy();
    window.location.hash = "#/zone/garage";
    window.dispatchEvent(new HashChangeEvent("hashchange"));
    expect(await screen.findByRole("heading", { level: 1, name: "Garage" })).toBeTruthy();
  });

  it("shows the not-found card when the zone shown is removed, and Back to Home opens the dashboard", async () => {
    window.location.hash = "#/zone/house";
    const routes = homeRoutes({
      zones: tree(),
      equipments: [
        light("l", "Garage light", "garage", false),
        light("h", "House light", "house", false),
      ],
    });
    let zones = tree();
    routes["GET /api/v1/zones"] = () => ({ body: zones });
    routes["GET /api/v1/dashboard/widgets"] = { body: [] };
    mockApi(routes);
    storeSession();
    render(<App />);
    await openSocket();
    expect(await screen.findByRole("heading", { level: 1, name: "House" })).toBeTruthy();
    zones = [zone("root", "Home", [zone("garage", "Garage", [], "root")])];
    act(() =>
      FakeWebSocket.last.receive({ type: "zone.removed", zoneId: "house", zoneName: "House" }),
    );
    expect(await screen.findByText("Zone not found")).toBeTruthy();
    fireEvent.click(screen.getByRole("link", { name: "Back to Home" }));
    expect(await screen.findByText("No widgets configured")).toBeTruthy();
  });

  it("shows the first zone with equipments for a malformed hash, without crashing", async () => {
    window.location.hash = "#/zone/%";
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    expect(await screen.findByRole("heading", { level: 1, name: "House" })).toBeTruthy();
  });

  it("hides the sidebar below md and opens the zones in a drawer from the menu button", async () => {
    window.location.hash = "#/zone/house";
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    await screen.findByRole("heading", { level: 1, name: "House" });
    const aside = nav().closest("aside")!;
    expect(aside.className).toContain("hidden");
    expect(aside.className).toContain("md:flex");
    expect(screen.queryByRole("dialog")).toBeNull();
    const menu = screen.getByRole("button", { name: "Menu" });
    expect(menu.className).toContain("md:hidden");
    fireEvent.click(menu);
    const drawer = screen.getByRole("dialog");
    expect(
      within(drawer)
        .getAllByRole("link")
        .map((l) => l.textContent),
    ).toEqual(["Dashboard", "Home", "Garage", "House", "Modes", "My account"]); // Garage is folded: the active room is House
    fireEvent.click(within(drawer).getByRole("button", { name: "Close the menu" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("shows the mark and the wordmark in the sidebar and the drawer, not in the top bar", async () => {
    window.location.hash = "#/zone/house";
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    await screen.findByRole("heading", { level: 1, name: "House" });
    expect(within(nav().closest("aside")!).getByRole("img", { name: "Solite" })).toBeTruthy();
    const bar = screen.getByTestId("topbar-frame");
    expect(within(bar).queryByRole("img", { name: "Solite" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Menu" }));
    const drawer = screen.getByRole("dialog");
    expect(within(drawer).getByRole("img", { name: "Solite" })).toBeTruthy();
  });

  it("shows the top bar with the home's name and the room the page shows, and no connection strip", async () => {
    window.location.hash = "#/zone/house";
    await boot({
      zones: tree(),
      equipments: [light("l", "House light", "house", false)],
      settings: { "home.name": "Annex" },
    });
    await screen.findByRole("heading", { level: 1, name: "House" });
    const bar = screen.getByTestId("topbar-frame");
    await waitFor(() => expect(bar.textContent).toContain("Annex"));
    expect(bar.querySelector(".text-lead")!.textContent).toBe("Annex");
    // The room of the address, named after the home.
    expect(bar.querySelector(".text-micro")!.textContent).toBe("House");
    expect(screen.queryByText(/Connection lost/)).toBeNull();
  });

  it("reads the home's name when the home shows, even before the live connection opens", async () => {
    mockApi(homeRoutes({ zones: tree(), equipments: [], settings: { "home.name": "Annex" } }));
    storeSession();
    render(<App />);
    // The socket is never opened here.
    await waitFor(() =>
      expect(screen.getByTestId("topbar-frame").querySelector(".text-lead")!.textContent).toBe(
        "Annex",
      ),
    );
  });

  it("names no room in the top bar, and marks none in the sidebar, for a zone id that is gone", async () => {
    window.location.hash = "#/zone/nowhere";
    await boot({ zones: tree(), equipments: [light("l", "Garage light", "garage", false)] });
    await screen.findByText("Zone not found");
    expect(screen.getByTestId("topbar-frame").textContent).not.toContain("Garage");
    expect(within(nav()).queryByRole("link", { current: "page" })).toBeNull();
  });

  it("says the administration page in the top bar", async () => {
    window.location.hash = "#/devices";
    await boot({ zones: tree() });
    await waitFor(() =>
      expect(screen.getByTestId("topbar-frame").querySelector(".text-micro")!.textContent).toBe(
        "Devices",
      ),
    );
  });

  it("closes the drawer when a zone is picked in it", async () => {
    window.location.hash = "#/zone/house";
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    await screen.findByRole("heading", { level: 1, name: "House" });
    fireEvent.click(screen.getByRole("button", { name: "Menu" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByText("Garage"));
    expect(window.location.hash).toBe("#/zone/garage");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(await screen.findByRole("heading", { level: 1, name: "Garage" })).toBeTruthy();
  });

  it("names the navigation in the language of the page", async () => {
    // The first refresh of the page applies the account's language (spec 078).
    const tokens = authTokens();
    const french = { ...tokens, user: { ...tokens.user, preferences: { language: "fr" } } };
    try {
      await boot({ zones: tree() }, { "POST /api/v1/auth/refresh": { body: french } });
      expect(await screen.findByRole("navigation", { name: "Principale" })).toBeTruthy();
    } finally {
      setLanguage("en");
    }
  });

  it("shows the text of a store whose fetch failed", async () => {
    const routes = homeRoutes({ zones: tree() });
    routes["GET /api/v1/zones"] = () => {
      throw new TypeError("Failed to fetch");
    };
    mockApi(routes);
    storeSession();
    render(<App />);
    await openSocket();
    expect(await screen.findByText("Cannot reach Solite")).toBeTruthy();
  });

  it("updates the aggregate and the light live, without reloading", async () => {
    window.location.hash = "#/zone/garage";
    await boot({
      zones: tree(),
      equipments: [light("l", "Garage light", "garage", false)],
      aggregation: { garage: aggregate({ lightsTotal: 1, lightsOn: 0 }) },
    });
    expect(await screen.findByText("light off")).toBeTruthy();
    act(() =>
      FakeWebSocket.last.receive([
        {
          type: "zone.data.changed",
          zoneId: "garage",
          aggregatedData: aggregate({ lightsTotal: 1, lightsOn: 1, temperature: 12.6 }),
        },
      ]),
    );
    expect(await screen.findByText("1 light on")).toBeTruthy();
  });

  it("shows the devices page at #/devices, with the Administration section open and Devices marked", async () => {
    window.location.hash = "#/devices";
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    expect(await screen.findByRole("heading", { level: 1, name: "Devices" })).toBeTruthy();
    const entry = within(nav()).getByRole("link", { name: "Devices" });
    expect(entry.getAttribute("aria-current")).toBe("page");
    expect(screen.queryByText("House light")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Menu" }));
    const drawer = screen.getByRole("dialog");
    expect(within(drawer).getByRole("link", { name: "Devices" })).toBeTruthy();
    fireEvent.click(within(drawer).getByText("Garage"));
    expect(window.location.hash).toBe("#/zone/garage");
  });

  it.each(["", "#", "#/", "#/dashboard"])(
    "opens the dashboard at the address %j, with Dashboard first in the menu and marked (spec 075)",
    async (hash) => {
      window.location.hash = hash;
      await boot(
        { zones: tree(), equipments: [light("l", "Garage light", "garage", true)] },
        { "GET /api/v1/dashboard/widgets": { body: [] } },
      );
      expect(await screen.findByText("No widgets configured")).toBeTruthy();
      const links = within(nav()).getAllByRole("link");
      expect(links[0].textContent).toBe("Dashboard");
      expect(links[0].getAttribute("aria-current")).toBe("page");
      expect(links[1].textContent).toBe("Home");
      // No room marked, and the top bar names the page.
      expect(
        within(nav()).getByText("Garage").closest("a")!.getAttribute("aria-current"),
      ).toBeNull();
      expect(screen.getByTestId("topbar-frame").textContent).toContain("Dashboard");
    },
  );

  it("opens a room at #/zone/<id>, and the root of the tree opens the root zone", async () => {
    await boot(
      { zones: tree(), equipments: [light("l", "House light", "house", false)] },
      { "GET /api/v1/dashboard/widgets": { body: [] } },
    );
    expect(await screen.findByText("No widgets configured")).toBeTruthy();
    fireEvent.click(within(nav()).getByText("House"));
    expect(await screen.findByRole("heading", { level: 1, name: "House" })).toBeTruthy();
    fireEvent.click(within(nav()).getByText("Home"));
    expect(window.location.hash).toBe("#/zone/root");
    expect(await screen.findByRole("heading", { level: 1, name: "Home" })).toBeTruthy();
  });

  it("closes the drawer when Dashboard is chosen in it", async () => {
    window.location.hash = "#/zone/house";
    await boot(
      { zones: tree(), equipments: [light("l", "House light", "house", false)] },
      { "GET /api/v1/dashboard/widgets": { body: [] } },
    );
    await screen.findByRole("heading", { level: 1, name: "House" });
    fireEvent.click(screen.getByRole("button", { name: "Menu" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByText("Dashboard"));
    expect(window.location.hash).toBe("#/dashboard");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("opens the devices page from the Administration section, and the room pages are unchanged", async () => {
    window.location.hash = "#/zone/garage";
    await boot({ zones: tree(), equipments: [light("l", "Garage light", "garage", false)] });
    await screen.findByRole("heading", { level: 1, name: "Garage" });
    expect(within(nav()).queryByRole("link", { name: "Devices" })).toBeNull();
    fireEvent.click(within(nav()).getByRole("button", { name: "Administration" }));
    fireEvent.click(within(nav()).getByRole("link", { name: "Devices" }));
    expect(window.location.hash).toBe("#/devices");
    expect(await screen.findByRole("heading", { level: 1, name: "Devices" })).toBeTruthy();
  });

  it.each([
    ["#/zones", "Home Topology", "Home Topology"],
    ["#/modes", "Modes", "Modes"],
    ["#/equipments", "Equipments", "Equipments"],
    ["#/devices", "Devices", "Devices"],
    ["#/plugins", "Plugins", "Plugins"],
    ["#/backup", "Backup / Restore", "Backup"],
    ["#/house", "Property", "Property"],
    ["#/sowel", "Sowel", "Sowel"],
    ["#/version", "Version", "Version"],
    ["#/resources", "Resources", "Resources"],
    ["#/users", "Users", "Users"],
    ["#/settings", "My account", "My account"],
  ])(
    "shows the page at %s with its sidebar entry marked and no room",
    async (hash, title, entry) => {
      window.location.hash = hash;
      await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
      expect(await screen.findByRole("heading", { level: 1, name: title })).toBeTruthy();
      expect(within(nav()).getByRole("link", { name: entry }).getAttribute("aria-current")).toBe(
        "page",
      );
      const marked = within(nav())
        .getAllByRole("link")
        .filter((a) => a.getAttribute("aria-current") === "page");
      expect(marked).toHaveLength(1);
    },
  );

  // Spec 078: one click on Français changes the sidebar and the top bar with the page.
  it("a language click in My account changes the sidebar and the top bar at once", async () => {
    window.location.hash = "#/settings";
    await boot(
      { zones: tree(), equipments: [], settings: {} },
      { "PUT /api/v1/me/preferences": { body: {} } },
    );
    expect(await screen.findByRole("heading", { level: 1, name: "My account" })).toBeTruthy();
    const header = screen.getByRole("banner");
    expect(within(nav()).getByRole("link", { name: "Dashboard" })).toBeTruthy();
    expect(header.textContent).toContain("Home");
    fireEvent.click(screen.getByRole("button", { name: "Français" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Mon compte" })).toBeTruthy();
    expect(within(nav()).getByRole("link", { name: "Accueil" })).toBeTruthy();
    expect(within(nav()).queryByRole("link", { name: "Dashboard" })).toBeNull();
    expect(header.textContent).toContain("Maison");
  });

  // Spec 077, R6: Sowel's `legacySettingsTarget`; an old link of a standard user stays on My account.
  it.each([
    ["#/settings?tab=general", "#/house", "Property"],
    ["#/settings?tab=system", "#/version", "Version"],
    ["#/settings?tab=admin", "#/users", "Users"],
  ])("sends the old %s link of an administrator to %s", async (old, hash, title) => {
    window.location.hash = old;
    await boot({ zones: tree(), equipments: [] });
    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeTruthy();
    expect(window.location.hash).toBe(hash);
  });

  it("keeps an old ?tab= link of a standard user on My account", async () => {
    window.location.hash = "#/settings?tab=general";
    await bootStandard();
    expect(await screen.findByRole("heading", { level: 1, name: "My account" })).toBeTruthy();
    expect(window.location.hash).toBe("#/settings?tab=general");
  });

  it.each([
    "#/house",
    "#/devices",
    "#/devices/dev-1",
    "#/discovery/solite",
    "#/plugins",
    "#/sowel",
  ])("sends a standard user from %s to the dashboard", async (address) => {
    window.location.hash = address;
    await bootStandard();
    await waitFor(() => expect(window.location.hash).toBe("#/dashboard"));
    expect(
      within(nav()).getByRole("link", { name: "Dashboard" }).getAttribute("aria-current"),
    ).toBe("page");
  });

  it.each(["#/version", "#/resources", "#/backup", "#/users"])(
    "sends a standard user from %s to the dashboard",
    async (address) => {
      window.location.hash = address;
      await bootStandard();
      await waitFor(() => expect(window.location.hash).toBe("#/dashboard"));
    },
  );

  it("does not read what is the administrator's when a standard user starts the home", async () => {
    window.location.hash = "#/zone/house";
    const api = await bootStandard();
    await screen.findByRole("heading", { level: 1, name: "House" });
    for (const key of [
      "GET /api/v1/settings",
      "GET /api/v1/integrations/solite/permit-join",
      "GET /api/v1/plugins",
      "GET /api/v1/system/version",
      "GET /api/v1/system/resources",
      "GET /api/v1/system/supervisor",
    ]) {
      expect(api.count(key), key).toBe(0);
    }
    // Sowel's fallback name, no skeleton.
    expect(screen.queryByTestId("home-name-skeleton")).toBeNull();
  });

  it("shows the equipment's page at #/equipments/<id>, Equipments marked in the sidebar", async () => {
    window.location.hash = "#/equipments/l";
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    expect(await screen.findByRole("heading", { level: 1, name: "House light" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 3, name: "Configuration" })).toBeTruthy();
    expect(
      within(nav()).getByRole("link", { name: "Equipments" }).getAttribute("aria-current"),
    ).toBe("page");
    expect(screen.queryByRole("heading", { level: 1, name: "Equipments" })).toBeNull();
  });

  it("shows the device's page at #/devices/<id>, Devices marked in the sidebar", async () => {
    window.location.hash = "#/devices/dev-1";
    await boot(
      {
        zones: tree(),
        equipments: [light("l", "House light", "house", false)],
        devices: [device("dev-1", "Relay")],
      },
      { "GET /api/v1/devices/dev-1": { body: deviceWithData("dev-1", "Relay", []) } },
    );
    expect(await screen.findByRole("heading", { level: 2, name: "Data" })).toBeTruthy();
    expect(screen.getByText("Relay")).toBeTruthy();
    expect(within(nav()).getByRole("link", { name: "Devices" }).getAttribute("aria-current")).toBe(
      "page",
    );
    expect(screen.queryByRole("heading", { level: 1, name: "Devices" })).toBeNull();
  });

  it.each([
    ["#/equipments/%", "Equipments"],
    ["#/equipments/", "Equipments"],
    ["#/devices/%", "Devices"],
    ["#/devices/", "Devices"],
  ])("shows the list at the malformed address %s", async (hash, title) => {
    window.location.hash = hash;
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeTruthy();
  });

  const PERMIT = "/api/v1/integrations/solite/permit-join";
  /** The radio as the route shows it: `POST` sets the window, `GET` reads it. */
  const radio = (): Record<string, Route> => {
    let state = { permitJoin: false, remaining: 0 };
    return {
      [`GET ${PERMIT}`]: () => ({ body: state }),
      [`POST ${PERMIT}`]: ({ body }) => {
        const time = (body as { time: number }).time;
        state = { permitJoin: time > 0, remaining: time };
        return { status: 202, body: state };
      },
    };
  };

  it.each(["#/discovery", "#/discovery/solite", "#/discovery/unknown"])(
    "%s lands on #/devices, replaced, with pairing allowed (spec 115, R3)",
    async (hash) => {
      window.location.hash = hash;
      const api = await boot({ zones: tree() }, radio());
      expect(await screen.findByRole("heading", { level: 1, name: "Devices" })).toBeTruthy();
      expect(window.location.hash).toBe("#/devices");
      await waitFor(() => expect(api.count(`POST ${PERMIT}`)).toBe(1));
      expect(api.calls.find((c) => c.key === `POST ${PERMIT}`)!.body).toEqual({ time: 180 });
      expect(await screen.findByText(/Pairing allowed/)).toBeTruthy();
      expect(
        within(nav()).getByRole("link", { name: "Devices" }).getAttribute("aria-current"),
      ).toBe("page");
    },
  );

  it("the sidebar's Discovery entry opens Devices with pairing allowed (spec 115, R3)", async () => {
    window.location.hash = "#/zone/house";
    const api = await boot(
      { zones: tree(), equipments: [light("l", "House light", "house", false)] },
      radio(),
    );
    await screen.findByRole("heading", { level: 1, name: "House" });
    fireEvent.click(within(nav()).getByRole("button", { name: "Administration" }));
    fireEvent.click(within(nav()).getByRole("link", { name: "Discovery" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Devices" })).toBeTruthy();
    await waitFor(() => expect(api.count(`POST ${PERMIT}`)).toBe(1));
    expect(window.location.hash).toBe("#/devices");
  });

  it("#/discovery while pairing is open posts nothing and the countdown goes on", async () => {
    window.location.hash = "#/discovery";
    const api = await boot(
      { zones: tree() },
      { [`GET ${PERMIT}`]: { body: { permitJoin: true, remaining: 100 } } },
    );
    expect(await screen.findByText(/Pairing allowed/)).toBeTruthy();
    expect(screen.getByText("100 s")).toBeTruthy();
    expect(api.count(`POST ${PERMIT}`)).toBe(0);
  });

  it("#/discovery by a standard user lands on #/dashboard (Devices is the administrator's), no POST, no error", async () => {
    window.location.hash = "#/discovery";
    const api = await bootStandard();
    await waitFor(() => expect(window.location.hash).toBe("#/dashboard"));
    expect(api.count(`POST ${PERMIT}`)).toBe(0);
    expect(api.count(`GET ${PERMIT}`)).toBe(0);
    expect(usePairing.getState().error).toBeNull();
  });

  it("lists the Administration entries in Sowel's groups and order", async () => {
    window.location.hash = "#/zone/house";
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    await screen.findByRole("heading", { level: 1, name: "House" });
    fireEvent.click(within(nav()).getByRole("button", { name: "Administration" }));
    expect(
      within(nav())
        .getAllByRole("link")
        .slice(-12, -1)
        .map((l) => l.textContent),
    ).toEqual([
      "Property",
      "Home Topology",
      "Equipments",
      "Devices",
      "Discovery",
      "Plugins",
      "Sowel",
      "Users",
      "Version",
      "Resources",
      "Backup",
    ]);
    fireEvent.click(within(nav()).getByText("Home Topology"));
    expect(window.location.hash).toBe("#/zones");
  });

  it("has no loose Administration entry under the rooms", async () => {
    window.location.hash = "#/zone/house";
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    await screen.findByRole("heading", { level: 1, name: "House" });
    for (const name of [
      "Devices",
      "Equipments",
      "Home Topology",
      "Property",
      "Discovery",
      "Plugins",
      "Sowel",
      "Version",
      "Resources",
      "Settings",
    ]) {
      expect(within(nav()).queryByRole("link", { name })).toBeNull();
    }
  });
});

describe("App, the gate (spec 029)", () => {
  it("setupRequired: the first-start screen, no home", async () => {
    mockApi({ "GET /api/v1/auth/status": { body: { setupRequired: true } } });
    render(<App />);
    expect(
      await screen.findByText("Create the first administrator account to get started."),
    ).toBeTruthy();
    expect(FakeWebSocket.instances).toEqual([]);
  });

  it("no stored token: the login screen, no socket", async () => {
    mockApi(homeRoutes({ zones: tree() }));
    render(<App />);
    expect(await screen.findByRole("button", { name: "Log in" })).toBeTruthy();
    expect(FakeWebSocket.instances).toEqual([]);
  });

  it("a stored token: the home, the socket offers the new token", async () => {
    await boot({ zones: tree(), equipments: [light("l", "House light", "house", false)] });
    expect(await screen.findByRole("navigation")).toBeTruthy();
    expect(FakeWebSocket.last.protocol).toEqual(["bearer.none", "bearer.access-1"]);
  });

  it("a stored token the host refuses: the login screen", async () => {
    storeSession();
    mockApi({
      ...homeRoutes({ zones: tree() }),
      "POST /api/v1/auth/refresh": {
        status: 401,
        body: { error: "Invalid or expired refresh token" },
      },
    });
    render(<App />);
    expect(await screen.findByRole("button", { name: "Log in" })).toBeTruthy();
  });

  it("a 403 setupRequired from a route shows the first-start screen", async () => {
    const routes = homeRoutes({ zones: tree() });
    routes["GET /api/v1/zones"] = {
      status: 403,
      body: { error: "Setup required", setupRequired: true },
    };
    mockApi(routes);
    storeSession();
    render(<App />);
    await openSocket();
    expect(
      await screen.findByText("Create the first administrator account to get started."),
    ).toBeTruthy();
    expect(localStorage.getItem("sowel_refresh_token")).toBeNull();
  });

  it("Log out leads to the login screen and closes the socket", async () => {
    const api = await boot({ zones: tree() });
    api.calls.length = 0;
    const socket = FakeWebSocket.last;
    fireEvent.click(within(nav()).getByRole("button", { name: "Log out" }));
    expect(await screen.findByRole("button", { name: "Log in" })).toBeTruthy();
    await waitFor(() => expect(socket.readyState).toBe(3));
  });

  it("an unreachable host: a message and a retry", async () => {
    vi.stubGlobal("fetch", () => Promise.reject(new TypeError("Failed to fetch")));
    render(<App />);
    expect(await screen.findByText("Cannot reach Solite")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });
});

describe("App, the safe-mode banner (spec 092)", () => {
  const ROUTE = "GET /api/v1/system/supervisor";
  const status = (mode: string) => ({
    body: {
      mode,
      bootCause: "panic",
      lastIncident: "panic",
      restartsLastHour: 3,
      restartsLastDay: 3,
    },
  });
  const SAFE = status("safe");
  const banner = () => screen.queryByText(/Safe mode: Solite restarted too often/);

  it("an administrator sees it on the dashboard and on another page", async () => {
    window.location.hash = "#/dashboard";
    await boot({ zones: tree() }, { [ROUTE]: SAFE });
    expect(await screen.findByText(/Safe mode: Solite restarted too often/)).toBeTruthy();
    window.location.hash = "#/resources";
    await waitFor(() => expect(window.location.hash).toBe("#/resources"));
    await screen.findByRole("heading", { level: 1, name: "Resources" });
    expect(banner()).toBeTruthy();
  });

  it("shows nothing when the route answers normal", async () => {
    const api = await boot({ zones: tree() }, { [ROUTE]: status("normal") });
    await waitFor(() => expect(api.count(ROUTE)).toBeGreaterThan(0));
    expect(banner()).toBeNull();
  });

  it("the login screen and the setup screen show no banner and do not read the route", async () => {
    const api = mockApi({
      "GET /api/v1/auth/status": { body: { setupRequired: true } },
      [ROUTE]: SAFE,
    });
    render(<App />);
    await screen.findByText("Create the first administrator account to get started.");
    expect(banner()).toBeNull();
    expect(api.count(ROUTE)).toBe(0);
    cleanup();
    resetStores();
    const login = mockApi({ ...homeRoutes({ zones: tree() }), [ROUTE]: SAFE });
    render(<App />);
    await screen.findByRole("button", { name: "Log in" });
    expect(banner()).toBeNull();
    expect(login.count(ROUTE)).toBe(0);
  });

  it("a standard user's session does not read the route and sees no banner", async () => {
    const api = await boot(
      { zones: tree(), equipments: [light("l", "House light", "house", false)] },
      { "POST /api/v1/auth/refresh": { body: standardTokens() }, [ROUTE]: SAFE },
    );
    await screen.findByRole("navigation");
    expect(api.count(ROUTE)).toBe(0);
    expect(banner()).toBeNull();
  });

  it("attached to a Sowel and safe: the safe-mode banner alone (spec 100)", async () => {
    await boot(
      { zones: tree() },
      {
        [ROUTE]: SAFE,
        "GET /api/v1/system/sowel": {
          body: {
            attached: true,
            name: "Sowel",
            url: null,
            attachedAt: "2026-11-29T10:00:00.000Z",
          },
        },
      },
    );
    await screen.findByText(/Safe mode: Solite restarted too often/);
    expect(screen.getAllByRole("status")).toHaveLength(1);
    expect(screen.queryByText(/Attached to Sowel/)).toBeNull();
    expect(screen.queryByText(/reads only/)).toBeNull();
  });

  it("a later read answering 401 sends the session to the login screen, banner gone", async () => {
    // The two first reads (start-up, first open) say safe; the third is refused, and so is the refresh that follows.
    let reads = 0;
    let refreshes = 0;
    await boot(
      { zones: tree() },
      {
        [ROUTE]: () =>
          ++reads <= 2 ? SAFE : { status: 401, body: { error: "Invalid or expired token" } },
        "POST /api/v1/auth/refresh": () =>
          ++refreshes === 1
            ? { body: authTokens() }
            : { status: 401, body: { error: "Invalid or expired refresh token" } },
      },
    );
    await screen.findByText(/Safe mode: Solite restarted too often/);
    await act(async () => {
      await useSupervisor.getState().fetch();
    });
    expect(await screen.findByRole("button", { name: "Log in" })).toBeTruthy();
    expect(banner()).toBeNull();
  });

  it("an older image whose route answers 404 shows no banner and no error", async () => {
    const api = await boot(
      { zones: tree() },
      { [ROUTE]: { status: 404, body: { error: "Not found" } } },
    );
    await waitFor(() => expect(api.count(ROUTE)).toBeGreaterThan(0));
    expect(banner()).toBeNull();
    expect(screen.queryByText(/not found/i)).toBeNull();
  });

  it("the start-up read shows the banner even if the socket never opens", async () => {
    mockApi({ ...homeRoutes({ zones: tree() }), [ROUTE]: SAFE });
    storeSession();
    render(<App />);
    // No openSocket(): the socket stays connecting.
    expect(await screen.findByText(/Safe mode: Solite restarted too often/)).toBeTruthy();
    expect(FakeWebSocket.last.readyState).not.toBe(1);
  });

  it("an administrator's first load reads the route twice, as /system/sowel", async () => {
    const api = await boot({ zones: tree() }, { [ROUTE]: SAFE });
    await waitFor(() => expect(api.count(ROUTE)).toBe(2));
    expect(api.count("GET /api/v1/system/sowel")).toBe(2);
  });
});
